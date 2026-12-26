package vigil.mod;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.nio.file.StandardCopyOption;
import java.security.MessageDigest;
import java.util.Arrays;

/**
 * Vigil itself is a library of machine code, on Windows the same one that Vigil.exe loads into a game. This puts the one for this
 * system on the disk, where it can be loaded from, and has Java load it. Everything else happens in the library (docs/plans/MOD.md).
 *
 * <p>Whatever goes wrong is one line in the game's log: a mod must not keep the game from starting.
 */
final class Library {
    /**
     * For each system: how Java's name of it begins, the processor, the library in the mod's file, and its name on the disk. By that
     * name the one for Windows knows that Java loaded it (vigil-handshake's MOD_FILE).
     */
    private static final String[][] LIBRARIES = {
        {"Windows", "amd64", "/vigil/windows-x64/Vigil.dll", "Vigil-mod.dll"},
        {"Linux", "amd64", "/vigil/linux-x64/libvigil.so", "libVigil-mod.so"},
        {"Mac OS X", "aarch64", "/vigil/macos/libvigil.dylib", "libVigil-mod.dylib"},
        {"Mac OS X", "x86_64", "/vigil/macos/libvigil.dylib", "libVigil-mod.dylib"},
    };

    /** Set in the whole of Java by the first one who asks: a mod loader has this class a second time. */
    private static final String ASKED = "vigil.asked";

    private Library() {
    }

    /** For a mod loader: loads the library, once, whoever asks. */
    static void load() {
        load(false);
    }

    /** For Java itself, without a mod loader. By the library's name Vigil knows that it is no mod. False: it could not be loaded. */
    static boolean loadWithJava() {
        return load(true);
    }

    private static boolean load(boolean withJava) {
        Object before = System.getProperties().putIfAbsent(ASKED, "yes");
        if (before != null) {
            return before.equals("yes");
        }
        try {
            String system = System.getProperty("os.name", ""), processor = System.getProperty("os.arch", "");
            String[] mine = null;
            for (String[] each : LIBRARIES) {
                if (system.startsWith(each[0]) && processor.equals(each[1]) && Library.class.getResource(each[2]) != null) {
                    mine = each;
                }
            }
            if (mine == null) {
                say("this file of the mod does not work on " + system + " (" + processor + ")");
                System.setProperty(ASKED, "failed");
                return false;
            }
            // (On Windows this is not offered: Vigil.exe connects to a game without a mod loader.)
            String name = withJava ? mine[3].replace("libVigil-mod", "libVigil-start") : mine[3];
            Path all = dataFolder(system).resolve("mod");
            if (withJava || !loadNewer(all, mine[2], name)) {
                load(resource(mine[2]), all, name);
            }
            return true;
        } catch (Throwable problem) {
            say("Vigil could not be loaded: " + problem);
            System.setProperty(ASKED, "failed");
            return false;
        }
    }

    /** A newer version that Vigil has fetched, if there is one. False: this file's own library is the one to load. */
    private static boolean loadNewer(Path all, String resource, String name) {
        String own;
        try {
            own = new String(resource("/vigil/version"), StandardCharsets.UTF_8).trim();
            // For Vigil, which wants to know what it can fetch: the number of these classes.
            byte[] about = (Newer.CLASSES + " " + own).getBytes(StandardCharsets.UTF_8);
            put(about, all.resolve("loader"));
        } catch (Exception problem) {
            say("a fetched version is not looked for: " + problem);
            return false;
        }
        for (String folder : new String[] {"next", "good"}) {
            try {
                byte[] library = new Newer(all, folder).library(resource, own);
                if (library != null) {
                    load(library, all, name);
                    return true;
                }
            } catch (Throwable problem) {
                say("the fetched version could not be loaded: " + problem);
            }
        }
        return false;
    }

    private static void load(byte[] library, Path all, String name) throws Exception {
        Path folder = all.resolve(hash(library)), file = folder.resolve(name);
        put(library, file);
        removeOthers(all, folder, name);
        System.load(file.toAbsolutePath().toString());
    }

    private static byte[] resource(String name) throws IOException {
        InputStream in = Library.class.getResourceAsStream(name);
        if (in == null) {
            throw new IOException("the mod's file has no " + name);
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

    /** Where Vigil keeps everything, by the library's own rule (vigil-runtime's paths.rs and sys/elsewhere.rs). */
    private static Path dataFolder(String system) {
        String given = System.getenv("VIGIL_DATA_DIR"), local = System.getenv("LOCALAPPDATA");
        if (given != null && !given.isEmpty()) {
            return Paths.get(given);
        }
        if (system.startsWith("Mac")) {
            return Paths.get(System.getProperty("user.home"), "Library", "Application Support", "Vigil");
        }
        if (!system.startsWith("Windows")) {
            String named = System.getenv("XDG_DATA_HOME");
            boolean whole = named != null && Paths.get(named).isAbsolute();
            return whole ? Paths.get(named, "Vigil") : Paths.get(System.getProperty("user.home"), ".local", "share", "Vigil");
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
    private static void removeOthers(Path all, Path current, String name) {
        File[] folders = all.toFile().listFiles();
        if (folders == null) {
            return;
        }
        for (File folder : folders) {
            if (folder.getName().matches("[0-9a-f]{16}") && !folder.getName().equals(current.getFileName().toString())) {
                new File(folder, name).delete();
                folder.delete(); // Only when it is empty.
            }
        }
    }

    static void say(String text) {
        System.out.println("[Vigil] " + text);
    }
}
