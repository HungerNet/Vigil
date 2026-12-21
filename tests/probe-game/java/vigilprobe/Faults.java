// The probe's fault variant (P9_PLAN.md §4.4): scripted Java exceptions and nulls at chosen reads
// and writes. The fault is named by the system property vigil.probe.fault, and it fires only when
// the product calls in through JNI (the caller's frame is native), so the script's own calls still
// work. How often and when it fires follows frame timing, so the events say only that it fired.
package vigilprobe;

public final class Faults {
    private static final String NAME = System.getProperty("vigil.probe.fault", "");
    private static volatile boolean fired;

    private Faults() {
    }

    private static boolean armed(String point) {
        if (!NAME.equals(point)) {
            return false;
        }
        StackTraceElement[] stack = Thread.currentThread().getStackTrace();
        // [0] getStackTrace, [1] armed, [2] throwAt/nullAt, [3] the stand-in member, [4] its caller
        return stack.length > 4 && stack[4].isNativeMethod();
    }

    /** At the end of the script: the event that says the fault fired. */
    static void report() {
        if (fired) {
            Probe.event("fault " + NAME + " fired");
        }
    }

    /** Throws when the fault named point is armed and the product made this call. */
    public static void throwAt(String point) {
        if (armed(point)) {
            fired = true;
            throw new IllegalStateException("probe fault: " + point);
        }
    }

    /** True when the fault named point is armed and the product made this call: answer null. */
    public static boolean nullAt(String point) {
        if (armed(point)) {
            fired = true;
            return true;
        }
        return false;
    }
}
