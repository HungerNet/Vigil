package vigil.mod;

/**
 * Where Java itself starts Vigil, for a game without a mod loader (docs/plans/INJECT_LINUX_MACOS.md): the game's launcher is told once to
 * start Java with {@code -javaagent:} and this file, and Java then calls this before the game's own beginning.
 */
public final class Agent {
    /** What a game's program begins with. Any other program that is started the same way is left alone: an installer, a server. */
    private static final String[] GAMES = {
        "net.minecraft.client.", "net.minecraft.launchwrapper.Launch", "com.moonsworth.lunar.", "net.fabricmc.loader.impl.launch.knot.KnotClient",
        "cpw.mods.", "net.neoforged.fml.startup.Client", "net.minecraftforge.bootstrap.", "org.prismlauncher.", "org.multimc.",
    };

    private Agent() {
    }

    /** Java's own name for a start in a game that runs already: the program vigil-inject asks for it (rust/crates/vigil-attach). */
    public static void agentmain(String options) {
        premain(options);
    }

    /**
     * Java's own name for it. Whatever happens in here, the game starts. {@code options}: what stands after {@code Vigil.jar=}; "always" is for a
     * launcher that is not named above, and for the tests.
     */
    public static void premain(String options) {
        if ("always".equals(options)) {
            Library.loadWithJava();
            return;
        }
        // (Its first word only: the rest is the game's business, and has the player's sign-in.)
        String started = System.getProperty("sun.java.command", "").split(" ", 2)[0];
        for (String game : GAMES) {
            if (started.startsWith(game)) {
                Library.loadWithJava();
                return;
            }
        }
    }
}
