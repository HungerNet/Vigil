package driver;

import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.nio.charset.StandardCharsets;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Random;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.Executor;
import java.util.concurrent.TimeUnit;

/** Starts a real Minecraft client and follows orders, one a line on the standard input (play.py). It answers with lines that begin with
 *  "DRIVER ". For tests in worlds of one's own only. */
public final class Driver {
    private static final String CLIENT = "net.minecraft.client.";
    private static Object mc;

    private Driver() {}

    interface Work {
        void run() throws Exception;
    }

    static void say(String s) {
        System.out.println("DRIVER " + s);
        System.out.flush();
    }

    /** On the client's thread, and waits for it. */
    static void onClient(Work work) throws Exception {
        CountDownLatch done = new CountDownLatch(1);
        Throwable[] thrown = {null};
        ((Executor) mc).execute(() -> {
            try {
                work.run();
            } catch (Throwable t) {
                thrown[0] = t;
            }
            done.countDown();
        });
        if (!done.await(60, TimeUnit.SECONDS)) throw new IllegalStateException("the client did not answer");
        if (thrown[0] != null) throw new Exception(thrown[0]);
    }

    static Object field(String name) throws Exception {
        return Names.get(mc, name);
    }

    /** Who has the open screen and what lies over it: the client, and since 26.2 its interface. */
    static Object shows() throws Exception {
        return Names.has(mc, "screen") ? mc : field("gui");
    }

    static Object shown(String name) throws Exception {
        Object shows = shows();
        return shows == null ? null : Names.get(shows, name); // (its interface comes late)
    }

    // ── A world ──────────────────────────────────────────────────────────────────────────────────

    /** The client has started: a screen stays the same for a second and nothing lies over it. */
    static void started() throws Exception {
        Thread render = null;
        while (render == null) {
            Thread.sleep(200);
            for (Thread t : Thread.getAllStackTraces().keySet()) if (t.getName().equals("Render thread")) render = t;
        }
        Names.loader = render.getContextClassLoader();
        // Some mods look for their classes with the loader of the thread that has a game's class loaded.
        Thread.currentThread().setContextClassLoader(Names.loader);
        Thread.sleep(500);
        while ((mc = Names.in(CLIENT + "Minecraft", "getInstance")) == null) Thread.sleep(200);
        Object was = null;
        for (int same = 0; same < 10; Thread.sleep(100)) {
            Object now = shown("screen");
            same = now != null && now == was && shown("overlay") == null ? same + 1 : 0;
            was = now;
        }
    }

    static void playing() throws Exception {
        int waits = 0;
        for (int same = 0; same < 10; Thread.sleep(100)) {
            if (++waits % 200 == 0) {
                say("waiting: screen " + Names.shortName(shown("screen")) + ", overlay " + Names.shortName(shown("overlay"))
                    + ", player " + (field("player") != null) + ", server " + (server() != null));
            }
            boolean in = field("player") != null && field("level") != null && shown("screen") == null && shown("overlay") == null;
            same = in ? same + 1 : 0;
        }
    }

    static Object server() throws Exception {
        return Names.call(mc, "getSingleplayerServer");
    }

    /** What "Open to LAN" does, but for this computer only: the game would listen on every network, which Windows asks its user about, and
     *  tell the network of the world. */
    static void publish(int port) throws Exception {
        Object server = server();
        Names.call(mc, "prepareForMultiplayer");
        Names.call(Names.call(mc, "getConnection"), "prepareKeyPair");
        Names.call(Names.call(server, "getConnection"), "startTcpServerListener", java.net.InetAddress.getByName("127.0.0.1"), port);
        Names.set(server, "publishedPort", port);
        String scope = "net.minecraft.server.MinecraftServer$MultiplayerScope";  // since 26.2
        if (Names.exists(scope)) Names.call(server, "setMultiplayerScope", Names.of(scope, "LAN"));
    }

    /** As the client does it when somebody clicks. Since 26.3 the server hears of it in a message of its own. */
    static void swing(Object me, Object hand) throws Exception {
        String punch = "net.minecraft.network.protocol.game.ServerboundPunchPacket";
        if (!Names.exists(punch)) {
            Names.call(me, "swing", hand);
            return;
        }
        Names.call(me, "swing", hand, Names.of("net.minecraft.world.item.component.SwingAnimation", "DEFAULT"), false);
        Names.call(Names.get(me, "connection"), "send", Names.of(punch, "INSTANCE"));
    }

    /** Runs a command, or several with " && " between them within one tick of the server; what comes after " && wait 2 && ", two ticks later. */
    static void command(String text) throws Exception {
        String[] parts = text.split(" && wait ", 2);
        if (parts.length == 2) {
            String[] rest = parts[1].split(" && ", 2);
            int[] at = new int[1];
            commands(parts[0], at, 0);
            commands(rest[1], at, Integer.parseInt(rest[0]));
        } else {
            commands(text, new int[1], 0);
        }
    }

    /** `at`: the tick in which the last ones ran; these do so many ticks after it. */
    private static void commands(String text, int[] at, int later) throws Exception {
        Object server = server();
        while (later > 0 && ((Number) Names.call(server, "getTickCount")).intValue() < at[0] + later) Thread.sleep(2);
        CountDownLatch done = new CountDownLatch(1);
        ((Executor) server).execute(() -> {
            try {
                at[0] = ((Number) Names.call(server, "getTickCount")).intValue();
                Object source = Names.call(server, "createCommandSourceStack");
                for (String one : text.split(" && ")) Names.call(Names.call(server, "getCommands"), "performPrefixedCommand", source, one);
            } catch (Throwable t) {
                t.printStackTrace();
                say("the command failed: " + text);
            }
            done.countDown();
        });
        done.await(30, TimeUnit.SECONDS);
    }

    static void screen(Object screen) throws Exception {
        onClient(() -> Names.call(shows(), "setScreen", screen == null ? new Names.Null(CLIENT + "gui.screens.Screen") : screen));
    }

    /** (26.1 and 26.2 also want to know whether it is shown in a world.) */
    static Object options(String name, Object before) throws Exception {
        Object options = Names.get(mc, "options");
        try {
            return Names.make(name, before, options);
        } catch (NoSuchMethodException e) {
            return Names.make(name, before, options, true);
        }
    }

    /** One of the game's own menus. */
    static void menu(String name) throws Exception {
        String at = CLIENT + "gui.screens.";
        Object none = new Names.Null(at + "Screen");
        onClient(() -> Names.call(shows(), "setScreen", switch (name) {
            case "TitleScreen" -> Names.make(at + name);
            case "PauseScreen" -> Names.make(at + name, true);
            case "OptionsScreen" -> options(at + "options." + name, none);
            case "JoinMultiplayerScreen" -> Names.make(at + "multiplayer." + name, none);
            default -> Names.make(at + "inventory." + name, field("player"));
        }));
    }

    /** What the loader's list of mods does when its button for Vigil's configuration is clicked; in Fabric's Mod Menu, from its own screen. */
    static void configuration() throws Exception {
        String id = "vigil";
        try {
            String menu = "com.terraformersmc.modmenu.";
            Names.type(menu + "ModMenu");
            onClient(() -> Names.call(shows(), "setScreen", Names.make(menu + "gui.ModsScreen", shown("screen"))));
            onClient(() -> Names.call(shows(), "setScreen", Names.in(menu + "ModMenu", "getConfigScreen", id, shown("screen"))));
            return;
        } catch (ClassNotFoundException other) {
            // NeoForge or Forge.
        }
        Object before = shown("screen");
        try {
            String neo = "net.neoforged.";
            Object of = ((java.util.Optional<?>) Names.call(Names.in(neo + "fml.ModList", "get"), "getModContainerById", id)).get();
            Object factory = ((java.util.Optional<?>) Names.in(neo + "neoforge.client.gui.IConfigScreenFactory", "getForMod", Names.call(of, "getModInfo"))).get();
            onClient(() -> Names.call(shows(), "setScreen", Names.call(factory, "createScreen", of, before)));
        } catch (ClassNotFoundException other) {
            String forge = "net.minecraftforge.";
            Object of = ((java.util.Optional<?>) forgesMod(forge + "fml.ModList", id)).get();
            Object factory = ((java.util.Optional<?>) Names.in(forge + "client.ConfigScreenHandler", "getScreenFactoryFor", Names.call(of, "getModInfo"))).get();
            onClient(() -> Names.call(shows(), "setScreen", ((java.util.function.BiFunction<Object, Object, Object>) factory).apply(mc, before)));
        }
    }

    /** What the mod loader says about Vigil: its version, then its description. */
    static String listed() throws Exception {
        String id = "vigil", fabric = "net.fabricmc.loader.api.FabricLoader";
        if (Names.exists(fabric)) {
            Object of = Names.call(((java.util.Optional<?>) Names.call(Names.in(fabric, "getInstance"), "getModContainer", id)).get(), "getMetadata");
            return Names.call(Names.call(of, "getVersion"), "getFriendlyString") + " | " + Names.call(of, "getDescription");
        }
        Object mod = Names.exists("net.neoforged.fml.ModList")
            ? Names.call(Names.in("net.neoforged.fml.ModList", "get"), "getModContainerById", id) : forgesMod("net.minecraftforge.fml.ModList", id);
        Object of = Names.call(((java.util.Optional<?>) mod).get(), "getModInfo");
        return Names.call(of, "getVersion") + " | " + Names.call(of, "getDescription");
    }

    /** (Forge's list was an object once, and is now the class itself.) */
    static Object forgesMod(String list, String id) throws Exception {
        Object mods;
        try {
            mods = Names.in(list, "get");
        } catch (NoSuchMethodException now) {
            return Names.in(list, "getModContainerById", id);
        }
        return Names.call(mods, "getModContainerById", id);
    }

    static void join(int port) throws Exception {
        String at = "127.0.0.1:" + port, data = CLIENT + "multiplayer.ServerData";
        onClient(() -> Names.in(CLIENT + "gui.screens.ConnectScreen", "startConnecting", shown("screen"), mc,
            Names.in(CLIENT + "multiplayer.resolver.ServerAddress", "parseString", at),
            Names.make(data, "test", at, Names.of(data + "$Type", "LAN")), false, null));
    }

    // ── A player ─────────────────────────────────────────────────────────────────────────────────

    private static final Map<String, String> KEYS = Map.of("up", "keyUp", "down", "keyDown", "left", "keyLeft", "right", "keyRight",
        "jump", "keyJump", "sneak", "keyShift", "sprint", "keySprint", "use", "keyUse", "attack", "keyAttack");

    static void key(String name, boolean down) throws Exception {
        Names.call(Names.get(field("options"), KEYS.get(name)), "setDown", down);
    }

    static double turn(double a) {
        a %= 360;
        return a >= 180 ? a - 360 : a < -180 ? a + 360 : a;
    }

    /** Breaks one block after another as the server hears it, a second and a half each: `down` blocks below the ground beside this player.
     *  Gives where that is from their eyes: turn and pitch. */
    static double[] dig(Object me, int tick, int down) throws Exception {
        int[][] around = {{2, 0}, {2, 1}, {1, 2}, {0, 2}, {-1, 2}, {-2, 1}, {-2, 0}, {-2, -1}, {-1, -2}, {0, -2}, {1, -2}, {2, -1}};
        int[] beside = down > 1 ? new int[] {tick / 30 % 2, tick / 60 % 2} : around[tick / 30 % around.length];
        double x = Names.number(me, "getX"), y = Names.number(me, "getY"), z = Names.number(me, "getZ");
        int bx = (int) Math.floor(x) + beside[0], by = (int) Math.floor(y + .01) - down, bz = (int) Math.floor(z) + beside[1];
        String action = tick % 30 == 6 ? "START_DESTROY_BLOCK" : tick % 30 == 26 ? "STOP_DESTROY_BLOCK" : null;
        if (action != null) {
            String packet = "net.minecraft.network.protocol.game.ServerboundPlayerActionPacket";
            Names.call(Names.get(me, "connection"), "send", Names.make(packet, Names.of(packet + "$Action", action),
                Names.make("net.minecraft.core.BlockPos", bx, by, bz), Names.of("net.minecraft.core.Direction", "UP")));
        }
        double dx = bx + .5 - x, dy = by + .5 - y - 1.62, dz = bz + .5 - z;
        return new double[] {Math.toDegrees(Math.atan2(dz, dx)) - 90, -Math.toDegrees(Math.atan2(dy, Math.hypot(dx, dz)))};
    }

    /** Sets an end crystal down two blocks ahead every second, and hits it a quarter of a second later: where that is, seen from the eyes. */
    static double[] crystal(Object me, int tick, Object hand, int[] hits) throws Exception {
        double x = Names.number(me, "getX"), y = Names.number(me, "getY"), z = Names.number(me, "getZ");
        int bx = (int) Math.floor(x) + 2, by = (int) Math.floor(y + .01) - 1, bz = (int) Math.floor(z);
        if (tick % 20 == 8) {
            Object on = Names.make("net.minecraft.world.phys.Vec3", bx + .5, by + 1.0, bz + .5);
            Object hit = Names.make("net.minecraft.world.phys.BlockHitResult", on, Names.of("net.minecraft.core.Direction", "UP"),
                Names.make("net.minecraft.core.BlockPos", bx, by, bz), false);
            Names.call(field("gameMode"), "useItemOn", me, hand, hit);
        }
        if (tick % 20 == 13) {
            for (Object e : (Iterable<?>) Names.call(field("level"), "entitiesForRendering")) {
                if (!Names.shortName(e).equals("EndCrystal") || Math.hypot(Names.number(e, "getX") - x, Names.number(e, "getZ") - z) > 4) continue;
                Names.call(field("gameMode"), "attack", me, e);
                swing(me, hand);
                hits[0]++;
                break;
            }
        }
        double dx = bx + .5 - x, dy = by + 2 - y - 1.62, dz = bz + .5 - z;
        return new double[] {Math.toDegrees(Math.atan2(dz, dx)) - 90, -Math.toDegrees(Math.atan2(dy, Math.hypot(dx, dz)))};
    }

    /** Moves `me` along a wide circle at a speed no key gives, and says where that faces. */
    static double glide(Object me, int tick, double speed, double up) throws Exception {
        double a = tick * speed / 11;  // a circle that stays in sight: a bot that sees nobody stands still
        Names.call(me, "setDeltaMovement", Math.cos(a) * speed, up, Math.sin(a) * speed);
        return Math.toDegrees(a) + 270;
    }

    /** Puts a block from the hand where there is none yet: under the next step of somebody who glides, or beside their way at the height of their feet. */
    static boolean build(Object me, Object hand, int tick, double speed, boolean beside) throws Exception {
        double a = tick * speed / 11, x = Names.number(me, "getX"), y = Names.number(me, "getY"), z = Names.number(me, "getZ");
        for (double ahead : beside ? new double[] {1} : new double[] {0, .5, 1}) {
            double out = beside ? 2 : 0;
            Object at = Names.make("net.minecraft.core.BlockPos", (int) Math.floor(x + Math.cos(a) * ahead + Math.sin(a) * out),
                (int) Math.floor(y + .01) - (beside ? 0 : 1), (int) Math.floor(z + Math.sin(a) * ahead - Math.cos(a) * out));
            if (!(Boolean) Names.call(Names.call(field("level"), "getBlockState", at), "isAir")) continue;
            Object on = Names.make("net.minecraft.world.phys.Vec3", Names.number(at, "getX") + .5, Names.number(at, "getY") + .5, Names.number(at, "getZ") + .5);
            Names.call(field("gameMode"), "useItemOn", me, hand,
                Names.make("net.minecraft.world.phys.BlockHitResult", on, Names.of("net.minecraft.core.Direction", "UP"), at, false));
            return true;
        }
        return false;
    }

    /** What this client wanted to send and has not yet: only the connection's own thread knows it. */
    private static final List<Runnable> KEPT = new java.util.ArrayList<>();
    private static Object keeps;
    private static boolean holds;

    /** Keeps back whatever this client sends, or lets it go, all at once. */
    static void hold(Object me, boolean on) throws Exception {
        Object channel = Names.get(Names.get(Names.get(me, "connection"), "connection"), "channel");
        ClassLoader from = channel.getClass().getClassLoader();
        String netty = "io.netty.channel.Channel";
        if (keeps != channel) {
            keeps = channel;
            Class<?> handler = Class.forName(netty + "Handler", true, from), context = Class.forName(netty + "HandlerContext", true, from);
            Object keeper = java.lang.reflect.Proxy.newProxyInstance(from, new Class<?>[] {Class.forName(netty + "OutboundHandler", true, from)}, (self, method, args) -> {
                String name = method.getName();
                switch (name) {
                    case "hashCode" -> { return System.identityHashCode(self); }
                    case "equals" -> { return self == args[0]; }
                    case "toString" -> { return "keeper"; }
                    case "handlerAdded", "handlerRemoved" -> { return null; }
                    default -> { }
                }
                // The context has the same methods, without itself in front, and hands on to the next one.
                Class<?>[] types = method.getParameterTypes();
                java.lang.reflect.Method next = context.getMethod(name.equals("exceptionCaught") ? "fireExceptionCaught" : name,
                    java.util.Arrays.copyOfRange(types, 1, types.length));
                Runnable go = () -> {
                    try {
                        next.invoke(args[0], java.util.Arrays.copyOfRange(args, 1, args.length));
                    } catch (ReflectiveOperationException e) {
                        throw new IllegalStateException(e);
                    }
                };
                if (holds && (name.equals("write") || name.equals("flush"))) KEPT.add(go);
                else go.run();
                return null;
            });
            Class.forName(netty + "Pipeline", true, from).getMethod("addLast", String.class, handler)
                .invoke(Class.forName("io.netty.channel.Channel", true, from).getMethod("pipeline").invoke(channel), "keeper", keeper);
        }
        ((java.util.concurrent.Executor) Class.forName("io.netty.channel.Channel", true, from).getMethod("eventLoop").invoke(channel)).execute(() -> {
            holds = on;
            if (on) return;
            KEPT.forEach(Runnable::run);
            KEPT.clear();
        });
    }

    /** bot MODE SECONDS [name=value]…: plays by itself, one step in each of the client's own ticks: a step by the clock would come twice in
     *  one tick and not at all in the next.
     *  "free" follows its values: turn (degrees a tick), pitch, hold (keys, with commas), pulse (key:ticks down:period, with commas), stab
     *  (every so many ticks). "legit" fights the nearest player as a person does, from `near` blocks and up to `far`; stab: with the attack
     *  key; block: raises the hand between two hits. lag (ticks:every so many): what it sends is kept back so long. "builder" bridges backwards. The rest are cheats, each named after what it does. */
    static void bot(String[] w) throws Exception {
        String mode = w[0];
        int ticks = Integer.parseInt(w[1]) * 20;
        Map<String, String> v = new java.util.HashMap<>();
        for (int i = 2; i < w.length; i++) v.put(w[i].split("=")[0], w[i].split("=")[1]);
        Random r = new Random(Long.parseLong(v.getOrDefault("seed", "1")));
        double speed = Double.parseDouble(v.getOrDefault("turn", "0")), looks = Double.parseDouble(v.getOrDefault("pitch", "0"));
        String[] hold = v.getOrDefault("hold", "").split(","), pulse = v.getOrDefault("pulse", "").split(",");
        double close = Double.parseDouble(v.getOrDefault("near", "2.4")), far = Double.parseDouble(v.getOrDefault("far", "2.9"));
        int stab = Integer.parseInt(v.getOrDefault("stab", "0"));
        String[] lag = v.getOrDefault("lag", "").split(":");
        boolean block = v.containsKey("block");
        Object hand = Names.of("net.minecraft.world.InteractionHand", "MAIN_HAND");
        int[] next = {5}, air = {0}, hits = {0}, late = {0}, frames = {1000}, last = {0};
        boolean[] stepped = {false};
        StringBuilder each = new StringBuilder();
        double[] error = {0, 0}, top = {0, 0, 0, 0}, fall = {0};
        for (int t = 0; t < ticks; t += stepped[0] ? 1 : 0) {
            int tick = t;
            onClient(() -> {
                Object me = field("player"), level = field("level"), you = null;
                stepped[0] = me == null || level == null || (Integer) Names.get(me, "tickCount") != last[0];
                if (!stepped[0]) return;
                if (me == null || level == null) {
                    Thread.sleep(50);
                    return;
                }
                int now = (Integer) Names.get(me, "tickCount");
                if (tick > 0 && now > last[0] + 1) late[0] += now - last[0] - 1;
                last[0] = now;
                if (lag.length == 2 && tick % Integer.parseInt(lag[1]) == 0) hold(me, tick < ticks - 20);
                if (lag.length == 2 && tick % Integer.parseInt(lag[1]) == Integer.parseInt(lag[0])) hold(me, false);
                if (tick % 20 == 10) frames[0] = Math.min(frames[0], (Integer) Names.call(mc, "getFps"));
                double near = 1e9, x = Names.number(me, "getX"), y = Names.number(me, "getY"), z = Names.number(me, "getZ");
                for (Object p : (List<?>) Names.call(level, "players")) {
                    double d = Math.hypot(Names.number(p, "getX") - x, Names.number(p, "getZ") - z);
                    if (p != me && d < near) {
                        near = d;
                        you = p;
                    }
                }
                double yaw = Names.number(me, "getYRot"), pitch = looks;
                if (tick > 0) {
                    double step = Math.hypot(x - top[0], z - top[1]);
                    top[2] = Math.max(top[2], step);
                    each.append(Math.round(step * 100)).append((Boolean) Names.call(me, "onGround") ? " " : "' ");
                }
                top[3] = Math.max(top[3], y);
                top[0] = x;
                top[1] = z;
                boolean hit = false, swing = false, press = false;
                if (mode.equals("free")) {
                    yaw += speed;
                    for (String k : hold) if (!k.isEmpty()) key(k, true);
                    for (String p : pulse) {
                        if (p.isEmpty()) continue;
                        String[] q = p.split(":");
                        key(q[0], tick % Integer.parseInt(q[2]) < Integer.parseInt(q[1]));
                    }
                    press = stab > 0 && tick % stab == stab / 2;
                } else if (you != null) {
                    double dx = Names.number(you, "getX") - x, dy = Names.number(you, "getY") - y, dz = Names.number(you, "getZ") - z;
                    double want = Math.toDegrees(Math.atan2(dz, dx)) - 90;
                    pitch = -Math.toDegrees(Math.atan2(dy, Math.max(near, .5)));
                    switch (mode) {
                        case "legit" -> {
                            if (tick % 7 == 0) {
                                error[0] = r.nextGaussian() * 5;
                                error[1] = r.nextGaussian() * 3;
                            }
                            yaw += turn(want + error[0] - yaw) * (.25 + r.nextDouble() * .2);
                            pitch += error[1];
                            key("up", near > close);
                            key("down", near < close - 1);
                            key("sprint", true);
                            key("left", tick / 23 % 3 == 0);
                            key("right", tick / 23 % 3 == 1);
                            key("jump", r.nextInt(40) == 0);
                            if (block) key("use", tick < next[0] - 3 && tick > next[0] - 9);
                            if (tick >= next[0]) {
                                swing = stab == 0;
                                hit = swing && Math.abs(turn(want - yaw)) < 20 && near < far;
                                press = stab > 0;
                                next[0] = tick + (stab > 0 ? stab : block ? 8 : 2) + r.nextInt(3);
                            }
                        }
                        case "builder" -> {
                            pitch = 77 + error[0];
                            yaw += error[1];
                            key("down", true);
                            if (tick >= next[0]) {
                                error[0] = r.nextGaussian() * 2;
                                error[1] = r.nextGaussian() * .3;
                                swing = true;
                                next[0] = tick + 5 + r.nextInt(5);
                            }
                            key("sneak", tick > next[0] - 3 - r.nextInt(2));
                        }
                        case "autoblock" -> {
                            key("use", true);
                            yaw = want;
                            hit = tick % 10 == 9 && near < 3;
                        }
                        case "aura" -> {
                            yaw = want + 140 + tick / 20 % 2 * 60;
                            hit = tick % 2 == 0 && near < 3;
                        }
                        case "snap" -> {
                            yaw = tick % 14 < 7 ? want : want + 90;
                            pitch = tick % 14 < 7 ? pitch : 20;
                            hit = tick % 14 == tick / 14 % 2 && near < 3;
                        }
                        case "reach" -> {
                            yaw = want + r.nextGaussian();
                            key("up", near > 5.2);
                            key("down", near < 4.6);
                            if (tick >= next[0]) {
                                hit = near < 5.8 && near > 4.2;
                                next[0] = tick + 2 + r.nextInt(3);
                            }
                        }
                        case "clicker" -> {
                            yaw = want;
                            swing = tick % 5 == 0;
                        }
                        case "speed" -> yaw = glide(me, tick, .55, -.1);
                        case "fly" -> yaw = glide(me, tick, .3, tick < 40 ? .2 : 0);
                        case "noslow" -> {
                            key("use", true);
                            yaw = glide(me, tick, .28, -.1);
                        }
                        case "hop" -> {
                            boolean ground = (Boolean) Names.call(me, "onGround");
                            fall[0] = ground ? .25 : (fall[0] - .08) * .98;
                            yaw = glide(me, tick, .45, fall[0]);
                        }
                        // A bridge over nothing, and a layer that is filled by somebody who runs along it on the ground.
                        case "bridge", "layer" -> {
                            build(me, hand, tick, .3, mode.equals("layer"));
                            yaw = glide(me, tick, .3, -.1);
                            pitch = 80;
                            swing = tick % 4 == 0;
                        }
                        // Over ground that is there already: what others see of it is a hand that swings with a block.
                        case "jumpbridge" -> {
                            yaw += 1.2;
                            pitch = 75;
                            key("up", true);
                            key("sprint", true);
                            // Three blocks in each jump (the game does not always show a swing less than 4 ticks after another), and two ticks
                            // on the ground after it: of a single one other players do not always hear, and see one long flight.
                            boolean stands = (Boolean) Names.call(me, "onGround");
                            key("jump", stands && air[0] == 0);
                            air[0] = stands ? 0 : air[0] + 1;
                            swing = air[0] % 4 == 2 && air[0] < 12;
                        }
                        case "edges" -> {
                            // Back and forth: whoever goes away is not seen any more after some thirty blocks.
                            pitch = 80;
                            key("down", tick / 100 % 2 == 0);
                            key("up", tick / 100 % 2 != 0);
                            key("sneak", tick % 8 < 2);
                            swing = tick % 8 == 1;
                        }
                        // By hand: looking at the block. "nuker" looks into the sky meanwhile, "tunnel" straight at one that others cover.
                        case "digger", "nuker", "tunnel" -> {
                            double[] at = dig(me, tick, mode.equals("tunnel") ? 3 : 1);
                            yaw = mode.equals("nuker") ? at[0] + 170 : at[0];
                            pitch = mode.equals("nuker") ? -40 : at[1];
                        }
                        case "crystals", "crystalaura" -> {
                            double[] at = crystal(me, tick, hand, hits);
                            boolean looksAt = mode.equals("crystals");
                            yaw = looksAt ? at[0] : at[0] + 170;
                            pitch = looksAt ? at[1] : -40;
                        }
                        // Critical hits: by a jump and a hit on the way down; and by telling the server of a hop that nobody makes.
                        case "jumpcrits", "crits" -> {
                            boolean jumps = mode.equals("jumpcrits");
                            yaw = want;
                            key("up", near > 2.2);
                            key("jump", jumps && tick % 30 == 10);
                            hit = tick % 30 == (jumps ? 19 : 10) && near < 3;
                            if (hit && !jumps) {
                                // (A server accepts one place in each tick of the client, and is told when that is over.)
                                String packet = "net.minecraft.network.protocol.game.Serverbound";
                                for (double hop : new double[] {.0625, .001}) {
                                    for (Object one : new Object[] {Names.make(packet + "MovePlayerPacket$Pos", x, y + hop, z, false, false),
                                                                    Names.of(packet + "ClientTickEndPacket", "INSTANCE")}) {
                                        Names.call(Names.get(me, "connection"), "send", one);
                                    }
                                }
                            }
                        }
                        default -> throw new IllegalArgumentException(mode);
                    }
                }
                Names.call(me, "setYRot", (float) yaw);
                Names.call(me, "setXRot", (float) Math.max(-90, Math.min(90, pitch)));
                if (hit) {
                    Names.call(field("gameMode"), "attack", me, you);
                    hits[0]++;
                }
                if (hit || swing) swing(me, hand);
                if (press) Names.call(mc, "startAttack");
                if (tick == ticks - 1) for (String k : KEYS.keySet()) key(k, false);
            });
            Thread.sleep(1);
        }
        say(String.format(Locale.ROOT, "bot %s: %d attacks, fastest %.2f blocks a tick, highest %.1f; %d frames a second at the least, %d ticks without a step",
                          mode, hits[0], top[2], top[3], frames[0], late[0]));
        say("steps of " + mode + ", in hundredths of a block, ' in the air: " + each);
    }

    /** What the chat would suggest for a command typed so far. */
    static Object suggested(String typed) throws Exception {
        Object connection = Names.call(mc, "getConnection");
        Object commands = Names.exists("net.minecraft.commands.SuggestionBox")
            ? Names.get(Names.call(connection, "commandSuggestions"), "dispatcher") : Names.call(connection, "getCommands");
        // (Brigadier has its own names in every game.)
        Object parsed = commands.getClass().getMethod("parse", String.class, Object.class).invoke(commands, typed, Names.call(connection, "getSuggestionsProvider"));
        Object found = ((java.util.concurrent.CompletableFuture<?>) commands.getClass().getMethod("getCompletionSuggestions", parsed.getClass())
            .invoke(commands, parsed)).get(5, java.util.concurrent.TimeUnit.SECONDS);
        java.util.List<String> texts = new java.util.ArrayList<>();
        for (Object one : (java.util.List<?>) found.getClass().getMethod("getList").invoke(found)) texts.add((String) one.getClass().getMethod("getText").invoke(one));
        return texts;
    }

    // ── Orders ───────────────────────────────────────────────────────────────────────────────────

    static void follow(String order) throws Exception {
        String[] w = order.split(" ", 2);
        switch (w[0]) {
            case "world" -> {
                String create = CLIENT + "gui.screens.worldselection.CreateWorldScreen";
                onClient(() -> Names.in(create, "testWorld", mc, (Runnable) () -> say("the world was given up")));
                while (!Names.shortName(shown("screen")).equals("CreateWorldScreen")) Thread.sleep(100);
                Object screen = shown("screen");
                onClient(() -> Names.call(screen, "onCreate"));
                // Since 26.2 this world is one of the "experimental" ones, which the game asks about.
                for (int i = 0; i < 100 && server() == null; Thread.sleep(100), i++) {
                    Object asks = shown("screen");
                    if (!Names.shortName(asks).equals("ConfirmScreen")) continue;
                    onClient(() -> Names.call(Names.get(asks, "callback"), "accept", true));
                    break;
                }
            }
            case "playing" -> playing();
            case "publish" -> {
                Names.call(server(), "setUsesAuthentication", false);
                onClient(() -> publish(Integer.parseInt(w[1])));
                say("published: " + Names.call(server(), "isPublished"));
            }
            case "join" -> join(Integer.parseInt(w[1]));
            case "relay" -> Relay.open(Integer.parseInt(w[1].split(" ")[0]), Integer.parseInt(w[1].split(" ")[1]));
            case "connection" -> Relay.set(w.length > 1 ? w[1] : "");
            case "command" -> command(w[1]);
            case "press" -> onClient(() -> key(w[1], true));
            case "release" -> onClient(() -> key(w[1], false));
            case "load" -> System.load(w[1]);
            case "chat" -> screen(Names.make(CLIENT + "gui.screens.ChatScreen", w.length > 1 ? w[1] : "", false));
            case "menu" -> menu(w[1]);
            case "configuration" -> configuration();
            case "listed" -> say("listed " + listed());
            // As the game does after an error of its own: it writes a report and closes.
            case "crash" -> onClient(() -> Names.call(mc, "delayCrash", Names.make("net.minecraft.CrashReport", "a test", new RuntimeException("a test"))));
            case "close" -> screen(null);
            case "screen" -> say("screen " + Names.shortName(shown("screen")));
            // The game does this once when a player leaves a server; here for so long that no waiting task gets through.
            case "drop" -> {
                for (long end = System.nanoTime() + 2_000_000_000L; System.nanoTime() < end; ) Names.call(mc, "dropAllTasks");
            }
            case "fps" -> onClient(() -> say("fps " + Names.call(mc, "getFps")));
            case "suggest" -> onClient(() -> say("suggested: " + suggested(w[1])));
            case "slot" -> onClient(() -> Names.call(Names.call(field("player"), "getInventory"), "setSelectedSlot", Integer.parseInt(w[1])));
            case "bot" -> bot(w[1].split(" "));
            case "stop" -> onClient(() -> Names.call(mc, "stop"));
            default -> throw new IllegalArgumentException(order);
        }
    }

    static void drive() {
        try (BufferedReader in = new BufferedReader(new InputStreamReader(System.in, StandardCharsets.UTF_8))) {
            started();
            say("ready");
            for (String line = in.readLine(); line != null; line = in.readLine()) {
                try {
                    follow(line);
                    say("done: " + line);
                } catch (Throwable t) {
                    t.printStackTrace();
                    say("failed: " + line + ": " + t);
                }
            }
        } catch (Throwable t) {
            t.printStackTrace();
            say("the driver failed: " + t);
        }
    }

    /** Driver NAMES FILE MAIN arguments of the game… */
    public static void main(String[] args) throws Exception {
        if (System.getenv("VIGIL_DATA_DIR") == null) throw new IllegalStateException("VIGIL_DATA_DIR is not set: this is started by play.py");
        Names.read(args[0], args[1]);
        Thread t = new Thread(Driver::drive, "driver");
        t.setDaemon(true);
        t.start();
        Class.forName(args[2]).getMethod("main", String[].class).invoke(null, (Object) java.util.Arrays.copyOfRange(args, 3, args.length));
    }
}
