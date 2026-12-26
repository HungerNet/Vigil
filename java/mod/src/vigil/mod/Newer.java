package vigil.mod;

import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.math.BigInteger;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.security.KeyFactory;
import java.security.MessageDigest;
import java.security.PublicKey;
import java.security.Signature;
import java.security.spec.X509EncodedKeySpec;
import java.util.ArrayList;
import java.util.List;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import java.util.zip.ZipEntry;
import java.util.zip.ZipInputStream;

/**
 * A newer Vigil than the one in this file, which Vigil has fetched because the player wanted it (vigil-runtime's new_version.rs): the file of the
 * newer mod and its offer lie in Vigil's folder, and the library in it is loaded instead of this file's own. These classes stay as they are.
 *
 * <p>There are two such folders: {@code next} has the newest version, {@code good} the last one that did well, for when the newest does not.
 *
 * <p>Anything could have been put into them. So nothing in it is used before the offer's signature is Vigil's owner's, and the file is
 * exactly the one that was signed for (docs/plans/MOD.md).
 */
final class Newer {
    /** The number of these classes. An offer says which it needs: a library that calls something new in them needs a new file of the mod. */
    static final int CLASSES = 1;

    /** Who may sign: x and y of the public key, as in vigil-launcher's update.rs. */
    private static final String KEY = "6937e8339be06ca70f2bc23bb45d7366029b525927b1c06665e06e0f6d7461ae"
            + "506162fb2e153fd911ebb7220092ac4d0aaff13e41e27cc1af5920b34e9dce44";
    /** What stands before them when a key of that kind is written down: the curve P-256, and that both numbers follow. */
    private static final String KIND = "3059301306072a8648ce3d020106082a8648ce3d03010703420004";

    private static final int MOST = 64 << 20;
    /** So often in a row a version may be started without a good end: Vigil takes the count away then (new_version.rs says when). */
    private static final int TRIES = 2;
    private static final int REFUSED = 9;

    private final Path offer, file, tries;

    Newer(Path all, String name) {
        Path folder = all.resolve(name);
        offer = folder.resolve("Vigil-Mod.update");
        file = folder.resolve("Vigil-Mod.jar");
        tries = folder.resolve("tries");
    }

    /** The newer version's library of that name, or null: there is none, or it is not to be used. */
    byte[] library(String name, String own) {
        String version = "?";
        try {
            if (!Files.isRegularFile(offer) || !Files.isRegularFile(file) || own.isEmpty()) {
                return null;
            }
            String line = signedLine();
            version = word(line, "\"version\": \"([0-9A-Za-z.-]+)\"");
            if (!word(line, "\"program\": \"([^\"]*)\"").equals("Vigil Mod")) {
                throw new IOException("it is not signed for the mod");
            }
            if (order(version, own) <= 0) {
                // This file of the mod is as new, or newer. (An old version is signed too, and may have an old fault.) It stays there: the
                // player can have another game with an older file.
                return null;
            }
            if (Integer.parseInt(word(line, "\"classes\": ([0-9]{1,6})")) > CLASSES) {
                return null; // Vigil tells the player that this one is to be had by hand.
            }
            int before = triesOf(version);
            if (before >= TRIES) {
                return null;
            }
            byte[] library = fromFile(name, line);
            Files.write(tries, (version + " " + (before + 1)).getBytes(StandardCharsets.UTF_8));
            Library.say("starting version " + version + ", which was fetched");
            return library;
        } catch (Exception problem) {
            Library.say("the fetched version " + version + " is not used: " + problem.getMessage());
            refuse(version);
            return null;
        }
    }

    /** Vigil reads it too: the player gets that version by hand. */
    void refuse(String version) {
        try {
            Files.write(tries, (version + " " + REFUSED).getBytes(StandardCharsets.UTF_8));
            Files.deleteIfExists(file);
        } catch (IOException ignored) {
            // Then it is looked at again at the next start.
        }
    }

    private int triesOf(String version) {
        try {
            String[] words = new String(Files.readAllBytes(tries), StandardCharsets.UTF_8).trim().split(" ");
            return words.length == 2 && words[0].equals(version) ? Integer.parseInt(words[1]) : 0;
        } catch (IOException | NumberFormatException none) {
            return 0;
        }
    }

    /** The offer: its first line, when the second is the owner's signature of it. */
    private String signedLine() throws Exception {
        if (Files.size(offer) > 1 << 16) {
            throw new IOException("its offer is none");
        }
        String[] lines = new String(Files.readAllBytes(offer), StandardCharsets.UTF_8).split("\n");
        PublicKey key = KeyFactory.getInstance("EC").generatePublic(new X509EncodedKeySpec(bytes(KIND + KEY)));
        Signature signature = Signature.getInstance("SHA256withECDSA");
        signature.initVerify(key);
        signature.update(lines[0].getBytes(StandardCharsets.UTF_8));
        if (lines.length < 2 || !signature.verify(inJavasForm(bytes(lines[1].trim())))) {
            throw new IOException("it is not signed by Vigil's owner");
        }
        return lines[0];
    }

    /** The library out of the mod's file, which is read once: what was compared is what is used. */
    private byte[] fromFile(String name, String line) throws Exception {
        long size = Long.parseLong(word(line, "\"size\": ([0-9]{1,9})"));
        if (size > MOST || Files.size(file) != size) {
            throw new IOException("its file has another size than the signed one");
        }
        byte[] all = Files.readAllBytes(file);
        if (!MessageDigest.isEqual(MessageDigest.getInstance("SHA-256").digest(all), bytes(word(line, "\"sha256\": \"([0-9a-f]{64})\"")))) {
            throw new IOException("its file is not the signed one");
        }
        try (ZipInputStream in = new ZipInputStream(new ByteArrayInputStream(all))) {
            for (ZipEntry entry = in.getNextEntry(); entry != null; entry = in.getNextEntry()) {
                if (("/" + entry.getName()).equals(name)) {
                    ByteArrayOutputStream library = new ByteArrayOutputStream(1 << 22);
                    byte[] part = new byte[1 << 16];
                    for (int n = in.read(part); n >= 0; n = in.read(part)) {
                        library.write(part, 0, n);
                    }
                    return library.toByteArray();
                }
            }
        }
        throw new IOException("its file has nothing for this system");
    }

    /** The first one: what is in the news comes after everything else. */
    private static String word(String line, String pattern) throws IOException {
        Matcher found = Pattern.compile(pattern).matcher(line);
        if (!found.find()) {
            throw new IOException("its offer cannot be read");
        }
        return found.group(1);
    }

    private static byte[] bytes(String hex) throws IOException {
        if (!hex.matches("([0-9a-fA-F]{2})+")) {
            throw new IOException("its offer cannot be read");
        }
        byte[] out = new byte[hex.length() / 2];
        for (int i = 0; i < out.length; i++) {
            out[i] = (byte) Integer.parseInt(hex.substring(2 * i, 2 * i + 2), 16);
        }
        return out;
    }

    /** The signature is two numbers of 32 bytes. Java wants each with its length: SEQUENCE { INTEGER r, INTEGER s }. */
    private static byte[] inJavasForm(byte[] two) throws IOException {
        if (two.length != 64) {
            throw new IOException("its signature is none");
        }
        ByteArrayOutputStream numbers = new ByteArrayOutputStream();
        for (int i = 0; i < 64; i += 32) {
            byte[] number = new BigInteger(1, java.util.Arrays.copyOfRange(two, i, i + 32)).toByteArray();
            numbers.write(2);
            numbers.write(number.length);
            numbers.write(number, 0, number.length);
        }
        ByteArrayOutputStream all = new ByteArrayOutputStream();
        all.write(0x30);
        all.write(numbers.size());
        all.write(numbers.toByteArray(), 0, numbers.size());
        return all.toByteArray();
    }

    private static final String[] BEFORE = {"dev", "alpha", "beta", "rc"};

    /** In the order of releases, as vigil-formats' version.rs has it: 1.0-dev.9, 1.0-dev.36, 1.0-alpha.1, 1.0, 1.0.1. */
    static int order(String a, String b) {
        String[] one = a.split("-", 2), two = b.split("-", 2);
        int main = compare(numbers(one[0], true), numbers(two[0], true));
        if (main != 0 || one.length != two.length) {
            return main != 0 ? main : two.length - one.length;
        }
        if (one.length < 2) {
            return 0;
        }
        int kind = kind(one[1]) - kind(two[1]);
        return kind != 0 ? kind : compare(numbers(one[1], false), numbers(two[1], false));
    }

    private static int kind(String before) {
        for (int i = 0; i < BEFORE.length; i++) {
            if (before.startsWith(BEFORE[i])) {
                return i;
            }
        }
        return 0;
    }

    private static List<Long> numbers(String text, boolean withoutLastZeros) {
        List<Long> all = new ArrayList<>();
        for (String part : text.split("[^0-9]+")) {
            if (!part.isEmpty()) {
                all.add(part.length() > 18 ? Long.MAX_VALUE : Long.parseLong(part));
            }
        }
        while (withoutLastZeros && !all.isEmpty() && all.get(all.size() - 1) == 0) {
            all.remove(all.size() - 1);
        }
        return all;
    }

    private static int compare(List<Long> a, List<Long> b) {
        for (int i = 0; i < Math.min(a.size(), b.size()); i++) {
            int order = Long.compare(a.get(i), b.get(i));
            if (order != 0) {
                return order;
            }
        }
        return a.size() - b.size();
    }
}
