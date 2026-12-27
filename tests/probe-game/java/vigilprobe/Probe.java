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
import net.minecraft.client.entity.EntityPlayerSP;

public final class Probe {
    static final List<String> events = new ArrayList<String>();
    static int exitCode = 0;
    // V15: the script's frames' cost (the loop's work, not its sleep) and the world pass's, with
    // -Dvigil.probe.timing=<file>.
    static boolean timing = false;
    static long frameNs = 0, worldNs = 0, frames = 0;
    // V13: each script frame's world pass in a framebuffer object (pixels and GL state digests), with
    // -Dvigil.probe.gl=<file>.
    static final String glFile = System.getProperty("vigil.probe.gl");
    static final List<String> glFrames = new ArrayList<String>();
    static boolean glMissing = false;
    /** V13: the world pass is being captured (the stand-ins draw as vanilla does). */
    public static boolean glDrawing = false;

    public static void main(String[] args) throws Exception {
        // (What follows the four is only there to be seen: a planted sign-in token, as a real game has one.)
        if (args.length < 4) {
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
        if (END != null && exitCode == 0) {
            if (END.equals("halt")) Runtime.getRuntime().halt(0);
            if (END.equals("return")) return;
        }
        System.exit(exitCode);
    }

    /** vigil.probe.end: how the game ends after the script (runtime_parity.py ends, ENDS). */
    private static final String END = System.getProperty("vigil.probe.end");
    /** The next call of Vigil's into a stand-in that Faults knows ends the game. */
    static volatile boolean endsInside;

    static void ending() {
        System.out.println("ending " + System.currentTimeMillis());
        System.out.flush();
    }

    /** A setting changed in the last frame, and what the disk held before it; then the end. */
    private static void end(Minecraft mc) throws java.io.IOException {
        for (long until = System.currentTimeMillis() + 1500; System.currentTimeMillis() < until;) frame(mc);
        java.nio.file.Path data = java.nio.file.Paths.get(System.getenv("VIGIL_DATA_DIR"));
        java.nio.file.Files.copy(data.resolve("config.json"), data.resolveSibling("config.before.json"));
        event(java.nio.file.Files.exists(data.resolve("history").resolve("players.json")) ? "history before" : "no history before");
        Script.key(Script.VK_F8, 0x42); // utilities.partyChat
        frame(mc);
        if (END.equals("inside")) {
            endsInside = true;
            while (true) frame(mc);
        }
        ending();
        if (END.equals("other")) {
            // Somebody else's shutdown hook takes its time, so the game draws on after Vigil has stopped.
            Runtime.getRuntime().addShutdownHook(new Thread("a slow hook") {
                public void run() {
                    Probe.pause(2500);
                }
            });
            new Thread("another") {
                public void run() {
                    System.exit(0);
                }
            }.start();
            for (long until = System.currentTimeMillis() + 500; System.currentTimeMillis() < until;) frame(mc);
            Script.key(Script.VK_F8, 0x42); // a Vigil that goes on changes the setting back, and saves it a second later
            while (true) frame(mc);
        }
        if (END.equals("kill")) pause(60000);
        if (END.equals("quit") || END.equals("halt")) Host.close();
    }

    public static void event(String e) {
        synchronized (events) {
            events.add(e);
        }
    }

    /** The events so far that start with one text and hold the other. */
    static int seen(String start, String text) {
        int n = 0;
        synchronized (events) {
            for (String e : events) if (e.startsWith(start) && e.contains(text)) ++n;
        }
        return n;
    }

    static int clientMain(String dll, Script script) {
        if (!Host.open("Minecraft 1.8.9", 854, 480)) {
            System.err.println("no GL window: skipped");
            return 77;
        }
        Minecraft mc = new Minecraft();
        if (OVERLAY != null && OVERLAY[2].startsWith("before")) overlayEnters();
        System.load(dll);
        // The game runs while the runtime starts, as it does when Lunar injects it. With
        // vigil.probe.goOn (V14: a runtime that stops before it signals, or cannot start) the script runs anyway.
        int wait = Integer.getInteger("vigil.probe.readyWait", 60);
        boolean goOn = Boolean.getBoolean("vigil.probe.goOn");
        long deadline = System.currentTimeMillis() + wait * 1000L;
        while (true) {
            frame(mc);
            int s = Host.signals();
            if ((s & 2) != 0) {
                event("startup failed: " + Host.failReason().trim());
                if (goOn) break;
                return 3;
            }
            if ((s & 1) != 0) break;
            if (System.currentTimeMillis() > deadline) {
                event("not ready after " + wait + " s");
                if (goOn) break;
                return 4;
            }
        }
        if ((Host.signals() & 1) != 0) event("ready");
        if (OVERLAY != null && OVERLAY[2].startsWith("after")) overlayEnters();
        timing = true;
        long longest = 0, last = System.nanoTime();
        final long until = last + MINUTES * 60000000000L;
        do {
            for (int tick = 0; tick < script.ticks + script.held; ++tick) {
                script.tick(mc, tick);
                if (OVERLAY != null && OVERLAY[2].endsWith("leaves") && tick == script.ticks / 2) Host.overlayLeave();
                if (tick == STALL_TICK) pause(STALL_MS);
                frame(mc);
                long now = System.nanoTime();
                longest = Math.max(longest, now - last);
                last = now;
            }
            if (MINUTES > 0) events.clear(); // only what the process keeps counts (runtime_parity.py endure)
        } while (last < until);
        timing = false;
        if (OVERLAY != null) System.out.println("overlay " + java.util.Arrays.toString(Host.overlayCounts()));
        // A stalled machine reaches Vigil's timers before the script's next step (runtime_parity.py SLOW_MS).
        System.out.println("longest frame " + longest / 1000000 + " ms");
        if (glFile != null) {
            try {
                PrintWriter g = new PrintWriter(new OutputStreamWriter(new FileOutputStream(glFile), StandardCharsets.UTF_8));
                g.println(glMissing ? "no framebuffer objects" : "renderer " + Host.glRenderer());
                for (String l : glFrames) g.println(l);
                g.close();
            } catch (java.io.IOException e) {
                event("gl digests not written: " + e);
            }
        }
        String timingFile = System.getProperty("vigil.probe.timing");
        if (timingFile != null) {
            try {
                PrintWriter t = new PrintWriter(new OutputStreamWriter(new FileOutputStream(timingFile), StandardCharsets.UTF_8));
                t.println("frames " + frames + " frameNs " + frameNs + " worldNs " + worldNs);
                t.println("renderer " + Host.glRenderer());
                t.close();
            } catch (java.io.IOException e) {
                event("timing not written: " + e);
            }
        }
        Faults.report();
        event("done");
        if (END != null) {
            try {
                end(mc);
            } catch (java.io.IOException e) {
                System.err.println("the end: " + e);
                return 2;
            }
        }
        return 0;
    }

    /** The pause after a frame: vigil.probe.frameMs plays a slow machine (runtime_parity.py --frame-ms). */
    private static final int FRAME_MS = Integer.getInteger("vigil.probe.frameMs", 16);
    /** One long pause at a tick plays a machine that stalls (runtime_parity.py --stall). */
    private static final int STALL_TICK = Integer.getInteger("vigil.probe.stallTick", -1);
    private static final int STALL_MS = Integer.getInteger("vigil.probe.stallMs", 0);

    /** Plays the script again and again for that long. */
    private static final int MINUTES = Integer.getInteger("vigil.probe.minutes", 0);
    /** vigil.probe.overlay = dll|how|when: another overlay "before" or "after" Vigil, "…-leaves" halfway again. */
    private static final String[] OVERLAY =
        System.getProperty("vigil.probe.overlay") == null ? null : System.getProperty("vigil.probe.overlay").split("\\|");

    private static void overlayEnters() {
        if (!Host.overlayEnter(OVERLAY[0], OVERLAY[1])) event("the overlay could not hook");
    }

    private static void pause(int ms) {
        try {
            Thread.sleep(ms);
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        }
    }

    /** Vigil draws at world coordinates where the game says the camera is at 0, and around the player where it does not say (cameraMoves). */
    private static boolean beginWorld() {
        EntityPlayerSP p = Minecraft.getMinecraft().thePlayer;
        if (p == null || !Boolean.getBoolean("vigil.probe.cameraMoves")) return Host.glBeginWorld(0, 0, 0);
        return Host.glBeginWorld((p.lastTickPosX + p.posX) / 2, (p.lastTickPosY + p.posY) / 2, (p.lastTickPosZ + p.posZ) / 2);
    }

    /** One pass of the client loop: input, scheduled tasks, the world pass, swap. */
    static void frame(Minecraft mc) {
        long start = System.nanoTime();
        Faults.inFrame = true;
        Host.pump();
        Faults.inFrame = false;
        long[] input = Host.takeInput();
        for (int i = 0; i + 1 < input.length; i += 2) event("input " + input[i] + " " + input[i + 1]);
        Faults.inFrame = true;
        mc.runScheduledTasks();
        boolean gl = timing && glFile != null && !glMissing && beginWorld();
        if (timing && glFile != null && !gl) glMissing = true;
        glDrawing = gl;
        long world = System.nanoTime();
        mc.renderGlobal.renderEntities(mc.thePlayer, null, 0.5f);
        world = System.nanoTime() - world;
        glDrawing = false;
        if (gl) {
            long[] d = Host.glEndWorld();
            glFrames.add("frame " + frames + " pixels=" + Long.toHexString(d[0]) + " state=" + Long.toHexString(d[1]) + " drawn=" + d[2]);
        }
        Host.swap();
        Faults.inFrame = false;
        if (timing) {
            frameNs += System.nanoTime() - start;
            worldNs += world;
            ++frames;
        }
        pause(FRAME_MS);
    }
}
