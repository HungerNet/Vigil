// The probe game (P9_PLAN.md §4.4): a client loop on "Client thread" over the stand-ins, with the
// product Vigil.dll loaded into it. Records what reached the game.
//
//   java -Xcheck:jni -cp <classes> vigilprobe.Probe <VigilProbeHost.dll> <Vigil.dll> <script> <out.txt>
//
// VIGIL_DATA_DIR must name the probe's own data folder (G8): the probe refuses to start without it.
// Exit codes: 0 done, 3 the runtime signalled a startup failure, 4 it never became ready,
// 77 no GL window (skipped), 2 usage.
package vigilprobe;

import java.io.FileOutputStream;
import java.io.OutputStreamWriter;
import java.io.PrintWriter;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.client.Minecraft;

public final class Probe {
    static final List<String> events = new ArrayList<String>();
    static int exitCode = 0;

    public static void main(String[] args) throws Exception {
        if (args.length != 4) {
            System.err.println("usage: vigilprobe.Probe <VigilProbeHost.dll> <Vigil.dll> <script> <out.txt>");
            System.exit(2);
        }
        String data = System.getenv("VIGIL_DATA_DIR");
        if (data == null || data.isEmpty()) {
            System.err.println("VIGIL_DATA_DIR is not set: the probe never runs on the real data folder");
            System.exit(2);
        }
        System.load(args[0]);
        if (!Host.prepareSignals()) {
            System.err.println("could not create the launcher's handshake objects");
            System.exit(2);
        }
        final String dll = args[1];
        final Script script = Script.named(args[2]);
        if (script == null) {
            System.err.println("unknown script " + args[2]);
            System.exit(2);
        }
        Thread client = new Thread(new Runnable() {
            public void run() {
                exitCode = clientMain(dll, script);
            }
        }, "Client thread");
        client.start();
        client.join();
        PrintWriter out = new PrintWriter(new OutputStreamWriter(new FileOutputStream(args[3]), StandardCharsets.UTF_8));
        for (String e : events) out.println(e);
        out.close();
        System.exit(exitCode);
    }

    public static void event(String e) {
        synchronized (events) {
            events.add(e);
        }
    }

    static int clientMain(String dll, Script script) {
        if (!Host.open("Minecraft 1.8.9", 854, 480)) {
            System.err.println("no GL window: skipped");
            return 77;
        }
        Minecraft mc = new Minecraft();
        System.load(dll);
        // The game runs while the runtime starts, as it does when Lunar injects it.
        long deadline = System.currentTimeMillis() + 60000;
        while (true) {
            frame(mc);
            int s = Host.signals();
            if ((s & 2) != 0) {
                event("startup failed: " + Host.failReason().trim());
                return 3;
            }
            if ((s & 1) != 0) break;
            if (System.currentTimeMillis() > deadline) {
                event("not ready after 60 s");
                return 4;
            }
        }
        event("ready");
        for (int tick = 0; tick < script.ticks; ++tick) {
            script.tick(mc, tick);
            frame(mc);
        }
        Faults.report();
        event("done");
        return 0;
    }

    /** One pass of the client loop: input, scheduled tasks, the world pass, swap. */
    static void frame(Minecraft mc) {
        Faults.inFrame = true;
        Host.pump();
        Faults.inFrame = false;
        long[] input = Host.takeInput();
        for (int i = 0; i + 1 < input.length; i += 2) event("input " + input[i] + " " + input[i + 1]);
        Faults.inFrame = true;
        mc.runScheduledTasks();
        mc.renderGlobal.renderEntities(mc.thePlayer, null, 0.5f);
        Host.swap();
        Faults.inFrame = false;
        try {
            Thread.sleep(16);
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        }
    }
}
