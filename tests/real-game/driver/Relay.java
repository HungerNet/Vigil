package driver;

import java.io.IOException;
import java.net.InetAddress;
import java.net.ServerSocket;
import java.net.Socket;
import java.util.Arrays;
import java.util.Random;
import java.util.concurrent.BlockingQueue;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.locks.LockSupport;

/** A connection as some players have it, between a client and a server on this computer: everything arrives and in its order, but later. */
final class Relay {
    /** All in milliseconds. steady: always so much later. jitter: up to so much more, by chance. stall (and how often): nothing arrives for so
     *  long, and then all of it at once. wave (and how often): later and later until so much, and then less again. */
    private record Delays(double steady, double jitter, double stall, double stalls, double wave, double waves) {}

    private record Piece(long at, byte[] what) {}

    private interface Work {
        void run() throws Exception;
    }

    private static volatile Delays delays = new Delays(0, 0, 0, 1, 0, 1);

    private Relay() {}

    /** Whoever comes to `port` is passed on to `to`. */
    static void open(int port, int to) throws IOException {
        ServerSocket door = new ServerSocket(port, 4, InetAddress.getByName("127.0.0.1"));
        start(() -> {
            while (true) {
                Socket one = door.accept(), other = new Socket(InetAddress.getByName("127.0.0.1"), to);
                one.setTcpNoDelay(true);
                other.setTcpNoDelay(true);
                pass(one, other, 1);
                pass(other, one, 2);
            }
        });
    }

    /** "steady=100 jitter=150 stall=600:3000 wave=400:4000"; what is not named is none. */
    static void set(String text) {
        double[] v = {0, 0, 0, 1, 0, 1};
        for (String one : text.trim().split(" +")) {
            if (one.isEmpty()) continue;
            String[] name = one.split("="), n = name[1].split(":");
            int at = switch (name[0]) {
                case "steady" -> 0;
                case "jitter" -> 1;
                case "stall" -> 2;
                case "wave" -> 4;
                default -> throw new IllegalArgumentException(one);
            };
            for (int i = 0; i < n.length; i++) v[at + i] = Double.parseDouble(n[i]);
        }
        delays = new Delays(v[0], v[1], v[2], v[3], v[4], v[5]);
    }

    /** When what comes now goes on, in nanoseconds. */
    private static long goesOn(Random random) {
        Delays d = delays;
        double now = System.nanoTime() / 1e6, wave = now / d.waves % 1;
        double at = now + d.steady + random.nextDouble() * d.jitter + d.wave * (wave < .5 ? 2 * wave : 2 - 2 * wave);
        return (long) ((at + Math.max(0, d.stall - at % d.stalls)) * 1e6);
    }

    private static void pass(Socket from, Socket to, int seed) {
        BlockingQueue<Piece> waiting = new LinkedBlockingQueue<>();
        start(() -> {
            Random random = new Random(seed);
            byte[] all = new byte[1 << 16];
            long last = 0;
            try {
                for (int n; (n = from.getInputStream().read(all)) >= 0; ) {
                    last = Math.max(last, goesOn(random));
                    waiting.add(new Piece(last, Arrays.copyOf(all, n)));
                }
            } finally {
                waiting.add(new Piece(last, null));
            }
        });
        start(() -> {
            try (from; to) {
                for (Piece p = waiting.take(); p.what != null; p = waiting.take()) {
                    for (long left; (left = p.at - System.nanoTime()) > 0; ) LockSupport.parkNanos(left);
                    to.getOutputStream().write(p.what);
                }
            }
        });
    }

    private static void start(Work work) {
        Thread t = new Thread(() -> {
            try {
                work.run();
            } catch (Exception e) {
                // (One of the two has gone.)
            }
        }, "relay");
        t.setDaemon(true);
        t.start();
    }
}
