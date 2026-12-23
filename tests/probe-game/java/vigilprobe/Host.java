// The probe's native side (tests/probe-game/host/probe_host.cpp, VigilProbeHost.dll).
package vigilprobe;

public final class Host {
    private Host() {
    }

    static native boolean prepareSignals();

    /** Bit 1: the runtime signalled Ready; bit 2: Failed. */
    static native int signals();

    static native String failReason();

    /** Loads a DLL as the launcher does: Java does not know it, and it may unload itself. */
    static native boolean load(String dll);

    static native boolean loaded(String dll);

    static native boolean open(String title, int width, int height);

    static native void pump();

    static native void swap();

    /** The window's end, as LWJGL's: WM_CLOSE, then the context and the window destroyed. */
    static native void close();

    /** The test overlay (tests/probe-game/overlay) hooks this game: "inline", "import", "window" or "all". */
    static native boolean overlayEnter(String dll, String how);

    static native void overlayLeave();

    /**
     * While the overlay was in: {frames shown, messages sent, messages got}, and what it saw: {frames inline, frames by
     * import, messages, the deepest nesting of a hook in itself}.
     */
    static native long[] overlayCounts();

    static native void send(int message, long wParam, long lParam);

    /** (message, wParam) pairs that reached the game's window procedure since the last call. */
    static native long[] takeInput();

    /**
     * V13: binds a framebuffer object for the world pass (a fixed camera and state); false without one. (x, y, z): where the drawing's
     * own origin is, 0 for world coordinates.
     */
    static native boolean glBeginWorld(double x, double y, double z);

    /** V13: {pixels digest, GL state digest, pixels drawn} after the world pass; the framebuffer unbound. */
    static native long[] glEndWorld();

    /** V13: vanilla RenderGlobal.drawOutlinedBoundingBox, for the stand-in while the world pass is captured. */
    public static native void drawOutlinedBox(double minX, double minY, double minZ, double maxX, double maxY, double maxZ,
                                              int red, int green, int blue, int alpha);

    /** V13: the renderer the digests were taken on. */
    static native String glRenderer();
}
