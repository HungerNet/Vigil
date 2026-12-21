// The probe's native side (tests/probe-game/host/probe_host.cpp, VigilProbeHost.dll).
package vigilprobe;

final class Host {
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
}
