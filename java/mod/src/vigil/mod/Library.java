package vigil.mod;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.nio.file.StandardCopyOption;
import java.security.MessageDigest;
import java.util.Arrays;

/**
 * Vigil itself is a library of machine code, the same one that Vigil.exe loads into a game. This puts it on the disk, where
 * the system can load it from, and has Java load it. Everything else happens in the library (docs/plans/MOD.md).
 *
 * <p>Whatever goes wrong is one line in the game's log: a mod must not keep the game from starting.
 */
final class Library {
    /** By this name the library knows that Java loaded it (vigil-handshake's MOD_FILE). */
    static final String FILE = "Vigil-mod.dll";
    private static final String RESOURCE = "/vigil/windows-x64/Vigil.dll";

    private static boolean called;

    private Library() {
    }

    /** Loads the library, once, whoever asks. */
    static synchronized void load() {
        if (called) {
            return;
        }
        called = true;
        try {
            String system = System.getProperty("os.name", ""), processor = System.getProperty("os.arch", "");
            if (!system.startsWith("Windows") || !processor.equals("amd64")) {
                say("Vigil works on 64-bit Windows so far, not on " + system + " (" + processor + ")");
                return;
            }
            byte[] library = resource();
            Path all = dataFolder().resolve("mod"), folder = all.resolve(hash(library));
            Path file = folder.resolve(FILE);
            put(library, file);
            removeOthers(all, folder);
            System.load(file.toAbsolutePath().toString());
        } catch (Throwable problem) {
            say("Vigil could not be loaded: " + problem);
        }
    }

    private static byte[] resource() throws IOException {
        InputStream in = Library.class.getResourceAsStream(RESOURCE);
        if (in == null) {
            throw new IOException("the mod's file has no " + RESOURCE);
        }
        try {
            ByteArrayOutputStream all = new ByteArrayOutputStream(1 << 22);
            byte[] part = new byte[1 << 16];
            for (int n = in.read(part); n >= 0; n = in.read(part)) {
                all.write(part, 0, n);
            }
            return all.toByteArray();
        } finally {
            in.close();
        }
    }

    /** Where Vigil keeps everything, by the library's own rule (vigil-runtime's paths.rs). */
    private static Path dataFolder() {
        String given = System.getenv("VIGIL_DATA_DIR"), local = System.getenv("LOCALAPPDATA");
        if (given != null && !given.isEmpty()) {
            return Paths.get(given);
        }
        if (local != null && !local.isEmpty()) {
            return Paths.get(local, "Vigil");
        }
        return Paths.get(System.getProperty("user.home"), "AppData", "Local", "Vigil");
    }

    /**
     * Each version has a folder of its own: Windows does not let go of a file that another game still uses.
     */
    private static String hash(byte[] library) throws Exception {
        byte[] sum = MessageDigest.getInstance("SHA-256").digest(library);
        StringBuilder text = new StringBuilder();
        for (int i = 0; i < 8; i++) {
            text.append(String.format("%02x", sum[i]));
        }
        return text.toString();
    }

    /** The file as it must be: written if it is missing or damaged, whole or not at all. */
    private static void put(byte[] library, Path file) throws IOException {
        if (holds(file, library)) {
            return;
        }
        Files.createDirectories(file.getParent());
        Path part = Files.createTempFile(file.getParent(), "Vigil-mod", ".part");
        try {
            Files.write(part, library);
            Files.move(part, file, StandardCopyOption.REPLACE_EXISTING);
        } catch (IOException taken) {
            // Another game that starts now was faster, and uses it.
            if (!holds(file, library)) {
                throw taken;
            }
        } finally {
            Files.deleteIfExists(part);
        }
    }

    private static boolean holds(Path file, byte[] library) throws IOException {
        return Files.isRegularFile(file) && Files.size(file) == library.length
                && Arrays.equals(Files.readAllBytes(file), library);
    }

    /** Earlier versions' files, but for those that a game still uses. */
    private static void removeOthers(Path all, Path current) {
        File[] folders = all.toFile().listFiles();
        if (folders == null) {
            return;
        }
        for (File folder : folders) {
            if (folder.getName().matches("[0-9a-f]{16}") && !folder.getName().equals(current.getFileName().toString())) {
                new File(folder, FILE).delete();
                folder.delete(); // Only when it is empty.
            }
        }
    }

    private static void say(String text) {
        System.out.println("[Vigil] " + text);
    }
}
