// The probe's native side (tests/probe-game/host/probe_host.cpp, VigilProbeHost.dll).
package vigilprobe;

public final class Host {
    private Host() {
    }

    static native boolean prepareSignals();

    /** Bit 1: the runtime signalled Ready; bit 2: Failed. */
    static native int signals();

    static native String failReason();

    static native boolean open(String title, int width, int height);

    static native void pump();

    static native void swap();

    static native void send(int message, long wParam, long lParam);

    /** (message, wParam) pairs that reached the game's window procedure since the last call. */
    static native long[] takeInput();

    /** V13: binds a framebuffer object for the world pass (a fixed camera and state); false without one. */
    static native boolean glBeginWorld();

    /** V13: {pixels digest, GL state digest, pixels drawn} after the world pass; the framebuffer unbound. */
    static native long[] glEndWorld();

    /** V13: vanilla RenderGlobal.drawOutlinedBoundingBox, for the stand-in while the world pass is captured. */
    public static native void drawOutlinedBox(double minX, double minY, double minZ, double maxX, double maxY, double maxZ,
                                              int red, int green, int blue, int alpha);

    /** V13: the renderer the digests were taken on. */
    static native String glRenderer();
}
