package vigil.mod;

import java.io.IOException;
import java.io.InputStream;
import java.math.BigInteger;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.LinkOption;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.nio.file.StandardCopyOption;
import java.security.MessageDigest;
import java.util.Scanner;
import java.util.zip.ZipEntry;
import java.util.zip.ZipFile;

/**
 * A program of its own, which Vigil starts when a game has ended well with a fetched version and the player wants the mod's file replaced by it
 * (vigil-runtime's new_version.rs, docs/plans/MOD.md). Windows gives the file free only when the game is gone.
 *
 * <p>At every moment there is one whole file of the mod in the folder: the new one takes the old one's place in one step, and its name after that.
 */
final class Swap {
    /** So long the old file may still be in use. */
    private static final long PATIENCE_MS = 120_000;

    private Swap() {
    }

    /** The mod's file, the new one, its SHA-256, its version, and where to write what came of it. */
    public static void main(String[] given) throws IOException {
        String said;
        try {
            said = "the mod's file is now " + replace(Paths.get(given[0]), Paths.get(given[1]), given[2], given[3]);
        } catch (Exception problem) {
            said = "the mod's file could not be replaced: " + problem;
        }
        Files.write(Paths.get(given[4]), said.getBytes(StandardCharsets.UTF_8));
    }

    private static Path replace(Path old, Path source, String sum, String version) throws Exception {
        // A link leads to a file that somebody else looks after.
        if (!Files.isRegularFile(old, LinkOption.NOFOLLOW_LINKS)) {
            throw new IOException(old + " is not a file");
        }
        String before = versionOf(old);
        byte[] all = Files.readAllBytes(source);
        String is = String.format("%064x", new BigInteger(1, MessageDigest.getInstance("SHA-256").digest(all)));
        if (!is.equalsIgnoreCase(sum)) {
            throw new IOException("the new one is not the signed one");
        }
        // (No mod loader looks at a name that ends like this.)
        Path part = old.resolveSibling(old.getFileName() + ".new");
        try {
            Files.write(part, all);
            for (long end = System.nanoTime() + PATIENCE_MS * 1_000_000; ; Thread.sleep(300)) {
                try {
                    Files.move(part, old, StandardCopyOption.ATOMIC_MOVE, StandardCopyOption.REPLACE_EXISTING);
                    break;
                } catch (IOException used) {
                    if (System.nanoTime() > end) {
                        throw used;
                    }
                }
            }
        } finally {
            Files.deleteIfExists(part);
        }
        // Only a name that says the version changes. Launchers and players know the file by any other.
        Path name = old.resolveSibling("Vigil-Mod-" + version + ".jar");
        if (old.getFileName().toString().equals("Vigil-Mod-" + before + ".jar") && !Files.exists(name)) {
            try {
                return Files.move(old, name);
            } catch (IOException used) {
                // The next game has begun already. The name can stay.
            }
        }
        return old;
    }

    /** Which Vigil Mod the file is; an exception when it is none. */
    private static String versionOf(Path file) throws IOException {
        try (ZipFile zip = new ZipFile(file.toFile())) {
            ZipEntry entry = zip.getEntry("vigil/version");
            if (entry == null || zip.getEntry("vigil/mod/Library.class") == null) {
                throw new IOException(file + " is not the Vigil mod");
            }
            try (InputStream in = zip.getInputStream(entry); Scanner words = new Scanner(in, "UTF-8")) {
                return words.next();
            }
        }
    }
}
