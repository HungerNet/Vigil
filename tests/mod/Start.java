/**
 * A Java program that starts the Vigil mod as a mod loader does, for tools/ci/mod_checks.py: `java -cp Vigil-mod.jar Start.java`.
 * It says when the mod is loaded and lives until its input ends. (NeoForge's class is the one without a loader's type in it.)
 */
public class Start {
    public static void main(String[] args) throws Exception {
        for (int i = 0; i < 2; i++) {
            Class.forName("vigil.mod.NeoForge").getConstructor().newInstance();
        }
        System.out.println("started");
        while (System.in.read() >= 0) {
        }
        System.out.println("ended");
    }
}
