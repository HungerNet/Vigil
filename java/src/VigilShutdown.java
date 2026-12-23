// Vigil — writes what is unsaved when the game ends.
// Registered with Runtime#addShutdownHook; run() calls into Vigil.dll, which returns within two seconds.
public class VigilShutdown extends Thread {
    public VigilShutdown() {
        super("Vigil shutdown");
    }

    public void run() {
        nativeShutdown();
    }

    private static native void nativeShutdown();
}
