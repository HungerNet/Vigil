// A Java program Vigil cannot run in: it must say so and leave nothing behind. With the Minecraft stand-ins on the class
// path it is a game without a window; with this class and Host alone it is not Minecraft (runtime_parity.py failure).
//
//   java -cp <classes> vigilprobe.Starts <VigilProbeHost.dll> <Vigil.dll>
package vigilprobe;

public final class Starts {
    private Starts() {
    }

    public static void main(String[] args) throws Exception {
        if (System.getenv("VIGIL_DATA_DIR") == null) {
            System.err.println("VIGIL_DATA_DIR is not set: the probe never runs on the real data folder");
            System.exit(2);
        }
        System.load(args[0]);
        if (!Host.prepareSignals() || !Host.load(args[1])) {
            System.err.println("could not load Vigil.dll");
            System.exit(2);
        }
        // (Vigil waits 45 s for the game's thread and 45 s for its window; Vigil.exe gives it 120 s.)
        for (long until = System.currentTimeMillis() + 110000; Host.signals() == 0 && System.currentTimeMillis() < until;) {
            Thread.sleep(20);
        }
        System.out.println("signals " + Host.signals() + ": " + Host.failReason().trim());
        for (long until = System.currentTimeMillis() + 5000; Host.loaded(args[1]) && System.currentTimeMillis() < until;) {
            Thread.sleep(20);
        }
        System.out.println(Host.loaded(args[1]) ? "Vigil.dll stays" : "Vigil.dll is gone");
        System.gc();
        Thread.sleep(1000);
        System.out.println("done"); // and main returns: nothing of Vigil's may keep this program alive
    }
}
