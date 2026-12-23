// The probe's fault variant (P9_PLAN.md §4.4): scripted Java exceptions and nulls at chosen reads
// and writes. The fault is named by the system property vigil.probe.fault, and it fires only inside
// the client frame (where the runtime runs: the window pump, scheduled tasks, the world pass and the
// swap), so the script's own calls between frames still work. How often and when it fires follows
// frame timing, so the events say only that it fired. It is cheap (no stack walk, a preallocated
// exception without a stack trace), so the probe's cost stays the runtime's.
package vigilprobe;

public final class Faults {
    private static final String NAME = System.getProperty("vigil.probe.fault", "");
    private static final RuntimeException FAULT = new ProbeFault("probe fault: " + NAME);
    /** Set by Probe.frame around the parts of the frame where the runtime runs. */
    static volatile boolean inFrame;
    private static volatile boolean fired;

    private Faults() {
    }

    private static final class ProbeFault extends RuntimeException {
        ProbeFault(String message) {
            super(message, null, false, false);
        }
    }

    private static boolean armed(String point) {
        if (Probe.endsInside && inFrame) {
            Probe.ending();
            System.exit(0); // Vigil waits for this call's answer, and Java's end for Vigil
        }
        if (inFrame && NAME.equals(point)) {
            fired = true;
            return true;
        }
        return false;
    }

    /** At the end of the script: the event that says the fault fired. */
    static void report() {
        if (fired) {
            Probe.event("fault " + NAME + " fired");
        }
    }

    /** Throws when the fault named point is armed. */
    public static void throwAt(String point) {
        if (armed(point)) {
            throw FAULT;
        }
    }

    /** True when the fault named point is armed: answer null. */
    public static boolean nullAt(String point) {
        return armed(point);
    }
}
