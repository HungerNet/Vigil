package vigil.mod;

/**
 * Vigil's menu as what a mod list calls the configuration of a mod. The library makes the screen; as soon as the game shows it, Vigil's menu is
 * open, and when it is closed the game goes back to the screen before (vigil-runtime's game/runtime.rs).
 */
final class Config {
    private Config() {
    }

    /** Null as long as Vigil does not run. */
    static Object screen(Object before) {
        try {
            return make(before);
        } catch (UnsatisfiedLinkError notLoaded) {
            return null;
        }
    }

    private static native Object make(Object before);
}
