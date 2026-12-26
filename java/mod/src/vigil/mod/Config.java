package vigil.mod;

import java.lang.ref.WeakReference;

/**
 * Vigil's menu as what a mod list calls the configuration of a mod. The library makes the screen; as soon as the game shows it, Vigil's menu is
 * open, and when it is closed the game goes back to the screen before (vigil-runtime's game/runtime.rs).
 *
 * <p>When the player has Vigil wait for its key (vigil-dll's wait.rs), the button starts it instead, and the list stays where it is.
 */
final class Config {
    /** The list that has asked whether there is a configuration, while Vigil waited. */
    private static WeakReference<Object> asked = new WeakReference<>(null);

    private Config() {
    }

    /**
     * Null when Vigil does not run and does not wait. {@code asksBefore}: this mod list asks for the screen when it opens as well, to know
     * whether there is one; only when the same list asks again, the player has pressed the button.
     */
    static Object screen(Object before, boolean asksBefore) {
        try {
            Object screen = make(before);
            if (screen != null || !waits()) {
                return screen;
            }
            if (!asksBefore || asked.get() == before) {
                start();
            }
            asked = new WeakReference<>(before);
            return before;
        } catch (UnsatisfiedLinkError notLoaded) {
            return null;
        }
    }

    private static native Object make(Object before);

    private static native boolean waits();

    private static native void start();
}
