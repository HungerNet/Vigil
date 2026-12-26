/**
 * A Java program that starts the Vigil mod as a mod loader does, for tools/ci/mod_checks.py: `java -cp Vigil-mod.jar Start.java`.
 * It says when the mod is loaded and lives until its input ends. For a "g" in its input it starts a thread with the name of the game's. (What every loader's class calls: they themselves have their loader's types in them.)
 */
public class Start {
    public static void main(String[] args) throws Exception {
        java.lang.reflect.Method load = Class.forName("vigil.mod.Library").getDeclaredMethod("load");
        load.setAccessible(true);
        for (int i = 0; i < 2; i++) {
            load.invoke(null);
        }
        System.out.println("started");
        for (int c = System.in.read(); c >= 0; c = System.in.read()) {
            if (c == 'g') {
                Thread game = new Thread(() -> {
                    try {
                        Thread.sleep(Long.MAX_VALUE);
                    } catch (InterruptedException ended) {
                        // Nobody does.
                    }
                }, "Render thread");
                game.setDaemon(true);
                game.start();
            }
        }
        System.out.println("ended");
    }
}
