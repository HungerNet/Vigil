// The probe's scripts: what the scripted world does on each tick.
package vigilprobe;

import net.minecraft.client.Minecraft;
import net.minecraft.client.entity.AbstractClientPlayer;
import net.minecraft.client.gui.GuiChat;
import net.minecraft.client.gui.inventory.GuiChest;
import net.minecraft.client.multiplayer.WorldClient;
import net.minecraft.inventory.IInventory;
import net.minecraft.item.Item;
import net.minecraft.item.ItemStack;
import net.minecraft.potion.PotionEffect;
import net.minecraft.scoreboard.ScorePlayerTeam;
import net.minecraft.util.EnumChatFormatting;

abstract class Script {
    final int ticks;
    /** Frames spent waiting for something Vigil does (match): the script is that much longer. */
    int held = 0;

    Script(int ticks) {
        this.ticks = ticks;
    }

    abstract void tick(Minecraft mc, int tick);

    static final int WM_SETCURSOR = 0x20, WM_KEYDOWN = 0x100, WM_KEYUP = 0x101, WM_CHAR = 0x102, WM_SYSKEYDOWN = 0x104,
                     WM_SYSKEYUP = 0x105, WM_MOUSEMOVE = 0x200, WM_LBUTTONDOWN = 0x201, WM_LBUTTONUP = 0x202,
                     WM_LBUTTONDBLCLK = 0x203, WM_RBUTTONDOWN = 0x204, WM_RBUTTONUP = 0x205, WM_RBUTTONDBLCLK = 0x206,
                     WM_MBUTTONDOWN = 0x207, WM_MBUTTONUP = 0x208, WM_MOUSEWHEEL = 0x20A;
    static final int VK_BACK = 0x08, VK_RETURN = 0x0D, VK_SHIFT = 0x10, VK_CONTROL = 0x11, VK_MENU = 0x12, VK_ESCAPE = 0x1B,
                     VK_F2 = 0x71, VK_F6 = 0x75, VK_F7 = 0x76, VK_F8 = 0x77, VK_F9 = 0x78, VK_F11 = 0x7A;
    static final int ESCAPE_SCAN = 0x01, BACK_SCAN = 0x0E, RETURN_SCAN = 0x1C, CONTROL_SCAN = 0x1D, RSHIFT_SCAN = 0x36, ALT_SCAN = 0x38;

    /** A key press and release, as Windows posts them (repeat count 1, the scan code, the transition bits). */
    static void key(int vk, int scan) {
        Host.send(WM_KEYDOWN, vk, 1L | ((long) scan << 16));
        Host.send(WM_KEYUP, vk, 1L | ((long) scan << 16) | (3L << 30));
    }

    /** A left click at client coordinates (x, y). */
    static void click(int x, int y) {
        Host.send(WM_LBUTTONDOWN, 1, at(x, y));
        Host.send(WM_LBUTTONUP, 0, at(x, y));
    }

    /** Half a click: the interface sees the button's state once a frame, so down and up are ticks apart. */
    static void button(boolean down, int x, int y) {
        Host.send(down ? WM_LBUTTONDOWN : WM_LBUTTONUP, down ? 1 : 0, at(x, y));
    }

    /** Client coordinates as a mouse message carries them. */
    static long at(int x, int y) {
        return (x & 0xFFFFL) | ((long) (y & 0xFFFF) << 16);
    }

    /** The pointer at (x, y), and the cursor question Windows asks with it (in the client area). */
    static void move(int x, int y) {
        Host.send(WM_MOUSEMOVE, 0, at(x, y));
        Host.send(WM_SETCURSOR, 0, 1L | ((long) WM_MOUSEMOVE << 16));
    }

    static void character(char c) {
        Host.send(WM_CHAR, c, 1);
    }

    /** The chat screen with text typed in it; enter() sends it some ticks later. */
    static void type(Minecraft mc, String text) {
        mc.displayGuiScreen(new GuiChat(text));
    }

    static void enter() {
        key(VK_RETURN, RETURN_SCAN);
    }

    /** Escape while Vigil's menu is open: the first leaves a focused field, the last closes the menu. */
    static void escape(Minecraft mc) {
        if (mc.currentScreen != null && mc.currentScreen.getClass().getName().equals("VigilMenuScreen")) key(VK_ESCAPE, ESCAPE_SCAN);
    }

    static Script named(String name) {
        if (name.equals("idle")) {
            // The main menu: no world, no player.
            return new Script(120) {
                void tick(Minecraft mc, int tick) {
                }
            };
        }
        if (name.equals("bedwars")) {
            // A Bed Wars game: players move, chat arrives, one player is hurt, drinks a potion and leaves;
            // the shop opens and closes; the chat screen opens with a command typed; Right Shift opens the menu and Escape (twice) closes it.
            return new Script(240) {
                Worlds w;

                void tick(Minecraft mc, int tick) {
                    if (tick == 0) w = new Worlds(mc).joinBedWars();
                    w.tick(tick);
                    if (tick == 20) w.chat("\u00a7eProtect your bed and destroy the enemy beds.");
                    if (tick == 30) w.chat("\u00a79ProbeBlue\u00a77: \u00a7fgl hf");
                    if (tick == 50) w.hurt(1, 7.0f);
                    if (tick == 60) w.potion(0, 1, 1);
                    if (tick == 70) w.potion(2, 14, 0);
                    if (tick == 90) {
                        final ItemStack[] shop = new ItemStack[54];
                        shop[0] = new ItemStack(new Item(399), "\u00a7bQuick Buy");
                        shop[19] = new ItemStack(new Item(35), "\u00a7aWool");
                        shop[20] = new ItemStack(new Item(272), "\u00a7aStone Sword");
                        mc.displayGuiScreen(new GuiChest(3, new IInventory() {
                            public ItemStack getStackInSlot(int index) {
                                return index >= 0 && index < shop.length ? shop[index] : null;
                            }
                        }));
                    }
                    if (tick == 100) ((GuiChest) mc.currentScreen).hover(19);
                    if (tick == 105) click(400, 200);
                    if (tick == 110) click(400, 200);
                    if (tick == 120) mc.displayGuiScreen(null);
                    if (tick == 140) mc.displayGuiScreen(new GuiChat("/who"));
                    if (tick == 160) mc.displayGuiScreen(null);
                    if (tick == 165) key(VK_SHIFT, RSHIFT_SCAN);
                    if (tick == 175) key(VK_ESCAPE, ESCAPE_SCAN); // leaves the focused search field
                    if (tick == 178) key(VK_ESCAPE, ESCAPE_SCAN); // closes the menu
                    if (tick == 180) w.chat("\u00a7c\u00a7lBED DESTRUCTION > \u00a77Yellow Bed was destroyed by \u00a79ProbeBlue\u00a77!");
                    if (tick == 200) w.leave(2);
                    if (tick == 220) w.chat("\u00a79ProbeBlue \u00a77was killed by \u00a7cProbeSelf\u00a77. \u00a7b\u00a7lFINAL KILL!");
                }
            };
        }
        if (name.equals("lobby")) return lobby();
        if (name.equals("queue")) return queue();
        if (name.equals("commands")) return commands();
        if (name.equals("match")) return match();
        return null;
    }

    static final String[] COLORS = {"Black", "DarkBlue", "DarkGreen", "DarkAqua", "DarkRed", "Purple", "Gold", "Gray",
                                    "DarkGray", "Blue", "Green", "Aqua", "Red", "Pink", "Yellow", "White"};

    /** A lobby with a team of every colour (named by its prefix, its format or its suffix), then other
     *  servers, single player, a respawn, a jump of the tick counter, and the main menu. */
    static Script lobby() {
        return new Script(250) {
            Worlds w;

            void tick(Minecraft mc, int tick) {
                if (tick == 0) {
                    w = new Worlds(mc);
                    w.self(w.team("Self", "\u00a7a[VIP] ", EnumChatFormatting.GREEN)).floor(6);
                    EnumChatFormatting[] formats = EnumChatFormatting.values();
                    for (int i = 0; i < 16; ++i) {
                        String code = "\u00a7" + Integer.toHexString(i);
                        // By turns: the prefix alone, the format alone, the suffix alone, formatting codes first.
                        ScorePlayerTeam t = i % 4 == 0 ? w.team("T" + i, code, EnumChatFormatting.RESET)
                                : i % 4 == 1 ? w.team("T" + i, "", formats[i])
                                : i % 4 == 2 ? new ScorePlayerTeam("T" + i, "", code, EnumChatFormatting.RESET)
                                : w.team("T" + i, "\u00a7l\u00a7k" + code + "[" + i + "] ", formats[i]);
                        w.add(Worlds.profile("Probe" + COLORS[i]), 0, t, i == 3 ? 0 : i == 4 ? 6000 : 30 + i);
                    }
                    w.add(Worlds.profile("ProbeBare"), 0, null, 50);
                    w.add(Worlds.profile("ProbeNpc"), 0, null, -1);
                    w.sidebar("\u00a7e\u00a7lHYPIXEL", "\u00a77Lobby: \u00a7a3", " ", "Tokens: \u00a721,000", "\u00a7ewww.hypixel.net");
                    w.enter("hypixel.net");
                }
                if (w != null) w.tick(tick);
                switch (tick) {
                case 20:
                    w.chat("\u00a7aProbeGreen \u00a76joined the lobby!");
                    break;
                case 70: // another server: nothing there is Hypixel's
                    w = new Worlds(mc);
                    w.self(null).floor(4).add(Worlds.profile("ProbeOther"), 0, null, 60);
                    w.sidebar("\u00a7bBED WARS", "Mode: Doubles", "Players: 1/8").enter("play.example.net:25565");
                    break;
                case 90:
                    w.chat("Protect your bed");
                    break;
                case 120: // single player: no server at all
                    w = new Worlds(mc);
                    w.self(null).floor(4).enter(null);
                    break;
                case 150:
                    w.respawn();
                    break;
                case 160:
                    w.self.ticksExisted += 500;
                    break;
                case 170:
                    w.self.ticksExisted -= 50;
                    break;
                case 180: // back on Hypixel, its address with a port and a trailing dot
                    w = new Worlds(mc);
                    w.self(w.team("Self", "\u00a7f", EnumChatFormatting.WHITE)).floor(4);
                    w.add(Worlds.profile("ProbeMate"), 0, w.team("Mate", "\u00a7f", EnumChatFormatting.WHITE), 40);
                    w.sidebar("HYPIXEL", "Lobby: 4").enter(" MC.Hypixel.NET.:25565 ");
                    break;
                case 220:
                    w = null;
                    mc.join(null, null, null, null);
                    break;
                default:
                }
            }
        };
    }

    /** A queue on a fresh server (low entity ids), the next one with two parties by their ids and one that
     *  joins and quits in chat, then the same world as a game, a replay and an unknown place. */
    static Script queue() {
        return new Script(440) {
            Worlds w;

            Worlds queued(Minecraft mc, int first) {
                w = new Worlds(mc);
                w.self(null).floor(6);
                int[] ids = {first, first + 1, first + 9, first + 10, first + 20};
                String[] names = {"ProbeOne", "ProbeTwo", "ProbeThree", "ProbeFour", "ProbeFive"};
                for (int i = 0; i < ids.length; ++i) w.add(Worlds.profile(names[i]), ids[i], null, 40 + i);
                return w.sidebar("\u00a7e\u00a7lBED WARS", "Map: \u00a7aProbe", "Players: \u00a7a5/16", " ", "Starting in \u00a7a20s",
                                 "Mode: \u00a7aDoubles", "\u00a7ewww.hypixel.net").enter(Worlds.HOST);
            }

            void tick(Minecraft mc, int tick) {
                if (tick == 0) queued(mc, 41);
                if (tick == 100) queued(mc, 5001);
                w.tick(tick);
                switch (tick) {
                case 200:
                    w.chat("\u00a7bProbeSix\u00a7e has joined (\u00a7b6\u00a7e/\u00a7b16\u00a7e)!");
                    break;
                case 203:
                    w.chat("\u00a7bProbeSeven\u00a7e has joined (\u00a7b7\u00a7e/\u00a7b16\u00a7e)!");
                    w.chat("ProbeOne: hi has joined (all)");
                    break;
                case 265:
                    w.chat("\u00a7bProbeSix\u00a7e has quit!");
                    w.chat("\u00a7bProbeSeven\u00a7e has quit!");
                    break;
                case 330:
                    w.sidebar("\u00a7e\u00a7lBED WARS", "\u00a7cR \u00a7fRed: \u00a7a\u2714", "\u00a79B \u00a7fBlue: \u00a7a\u2714", "\u00a7ewww.hypixel.net");
                    break;
                case 370:
                    w.sidebar("\u00a7c\u00a7lATLAS", "Suspect: ProbeOne");
                    break;
                case 400:
                    w.sidebar("REPLAY", "Speed: 1x");
                    break;
                case 425:
                    w.sidebar(null);
                    break;
                default:
                }
            }
        };
    }

    /** The menu by its commands, keys and mouse, and the utilities' shortcuts, in a Bed Wars game. */
    static Script commands() {
        return new Script(640) {
            Worlds w;

            void tick(Minecraft mc, int tick) {
                if (tick == 0) w = new Worlds(mc).joinBedWars();
                w.tick(tick);
                switch (tick) {
                // Each utility's shortcut turns it off and on again; a held key repeats and changes nothing.
                case 20: case 32: key(VK_F6, 0x40); break;
                case 23: case 35: key(VK_F7, 0x41); break;
                case 26: case 38: key(VK_F8, 0x42); break;
                case 29: case 41: key(VK_F9, 0x43); break;
                case 44: Host.send(WM_KEYDOWN, VK_F6, 1L | (0x40L << 16) | (1L << 30)); break;
                case 50: type(mc, "/vigil help"); break;
                case 54: enter(); break;
                case 64: type(mc, "/vigil   HELP "); break;
                case 68: // the field is already empty when Enter arrives: the text read last counts
                    ((GuiChat) mc.currentScreen).clear();
                    enter();
                    break;
                case 78: type(mc, "/vigilant"); break;
                case 82: enter(); break;
                case 86: mc.displayGuiScreen(null); break;
                case 90: type(mc, "/vigil status"); break;
                case 94: enter(); break;
                case 104: move(500, 300); break;
                case 106: Host.send(WM_MOUSEWHEEL, (-120L & 0xFFFF) << 16, at(500, 300)); break;
                case 109: key(VK_F11, 0x57); key(VK_F2, 0x3C); break; // full screen and screenshots keep working
                case 112: move(88, 126); break;
                case 114: button(true, 88, 126); break; // the Overview page
                case 116: button(false, 88, 126); break;
                case 118: move(640, 48); break;  // the search field: the text cursor
                case 121: // clicks that do nothing where they land, with every other button message
                    for (int m : new int[] {WM_RBUTTONDOWN, WM_RBUTTONUP, WM_RBUTTONDBLCLK, WM_RBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP,
                                            WM_LBUTTONDBLCLK, WM_LBUTTONUP}) Host.send(m, 0, at(400, 470));
                    break;
                case 180: case 200: case 220: escape(mc); break; // after the briefing (3 s into the game; a tick takes 16 ms or more)
                case 240: type(mc, "/vigil search new session"); break;
                case 244: enter(); break;
                case 256: enter(); break; // runs the first result: a new session
                case 266: case 286: case 306: escape(mc); break;
                case 326: type(mc, "/vigil ProbeGreen"); break;
                case 330: enter(); break;
                case 344: case 364: case 384: escape(mc); break;
                case 404: type(mc, "/vigil Zed"); break;
                case 408: enter(); break;
                case 416: character('q'); break;
                case 418: character('\u00e9'); break;
                case 420: key(VK_BACK, BACK_SCAN); break;
                case 424: case 444: case 464: escape(mc); break;
                case 484: type(mc, "/vigil"); break;
                case 488: enter(); break;
                case 500: mc.displayGuiScreen(null); break; // the game closes the screen under the open menu
                case 520: type(mc, "/vigil reset"); break;
                case 524: enter(); break;
                case 536: type(mc, "/who"); break;
                case 539: key(VK_SHIFT, RSHIFT_SCAN); break; // the menu key types in an open screen
                case 542: enter(); break;
                case 545: mc.displayGuiScreen(null); break;
                case 550: // modifiers by side, as Windows sends them
                    key(VK_CONTROL, CONTROL_SCAN);
                    Host.send(WM_KEYDOWN, VK_CONTROL, 1L | ((long) CONTROL_SCAN << 16) | (1L << 24));
                    Host.send(WM_SYSKEYDOWN, VK_MENU, 1L | ((long) ALT_SCAN << 16) | (1L << 29));
                    Host.send(WM_SYSKEYUP, VK_MENU, 1L | ((long) ALT_SCAN << 16) | (3L << 30));
                    Host.send(WM_SYSKEYDOWN, VK_MENU, 1L | ((long) ALT_SCAN << 16) | (1L << 24) | (1L << 29));
                    break;
                case 554: // the pointer, the wheel and typing are the game's while the menu is closed
                    move(300, 200);
                    Host.send(WM_MOUSEWHEEL, 120L << 16, at(300, 200));
                    character('w');
                    break;
                case 570: type(mc, "/vigil ProbeGreen  "); break; // what a click on an alert writes: opens without Enter
                case 584: case 604: case 624: escape(mc); break;
                default:
                }
            }
        };
    }

    /** A game with a cheater (sprinting while blocking): alerts, the briefing, the highlight's levels, a
     *  report from the menu, the game's end, and a server change while the menu is open. */
    static Script match() {
        return new Script(600) {
            Worlds w;
            AbstractClientPlayer blue, cheat, nick, far;
            long since;      // the cheating began, or the first alert about it came
            boolean alerted;

            /** Both alerts about the cheater came, NoSlow's and AutoBlock's, each a chat line and a sound (a fault
             *  can lose either). A variant can blind one check: then 15 s after the other's alert (a check
             *  alerts again after 20 s). Or both: then after 15 s and 300 frames. */
            boolean caught() {
                int alerts = Math.max(Probe.seen("chat [Vigil] ", " ProbeCheat "), Probe.seen("sound ", "note.pling"));
                if (!alerted && alerts > 0) {
                    alerted = true;
                    since = System.nanoTime();
                }
                return alerts > 1 || System.nanoTime() - since > 15_000_000_000L && (alerted || held > 210);
            }

            /** The reminder of ProbeBlue, who is confirmed and not reported, came (2 s after the match's end). A fault can lose it. */
            boolean reminded() {
                return Probe.seen("chat [Vigil] ", "[Report]") > 0 || System.nanoTime() - since > 6_000_000_000L;
            }

            void tick(Minecraft mc, int frame) {
                int tick = frame - held;
                if (tick == 430) since = System.nanoTime();
                if (tick == 540 && !reminded()) {
                    ++held;
                    --tick;
                }
                if (tick == 200) since = System.nanoTime();
                boolean caught = tick > 200 && tick <= 290 && caught();
                if (tick == 290 && !caught) {
                    ++held;
                    --tick;
                }
                if (tick == 0) {
                    w = new Worlds(mc);
                    ScorePlayerTeam red = w.team("Red", "\u00a7cR \u00a7c", EnumChatFormatting.RED);
                    w.self(red).floor(8);
                    w.add(Worlds.profile("ProbeMate"), 0, red, 30);
                    blue = w.add(Worlds.profile("ProbeBlue"), 0, w.team("Blue", "\u00a79B \u00a79", EnumChatFormatting.BLUE), 45);
                    cheat = w.add(Worlds.profile("ProbeCheat"), 0, w.team("Yellow", "\u00a7eY \u00a7e", EnumChatFormatting.YELLOW), 60);
                    nick = w.add(Worlds.nickedProfile("ProbeNick"), 0, w.team("Green", "\u00a7aG \u00a7a", EnumChatFormatting.GREEN), 80);
                    far = w.add(Worlds.profile("ProbeFar"), 0, w.team("White", "\u00a7fW \u00a7f", EnumChatFormatting.WHITE), 90);
                    w.add(Worlds.profile("ProbeNpc"), 0, null, -1);
                    cheat.heldItem = new ItemStack(new Item(267), "Iron Sword");
                    nick.potions.add(new PotionEffect(2, 1));
                    nick.potions.add(new PotionEffect(8, 2));
                    // Blue stands in a corner: walls beside it and a ceiling over its edge.
                    for (int y = 64; y <= 66; ++y) w.world.blocks.put(WorldClient.key(-6, y, -5), 1);
                    w.world.blocks.put(WorldClient.key(-5, 66, -6), 1);
                    w.sidebar("\u00a7e\u00a7lBED WARS", "\u00a7cR \u00a7fRed: \u00a7a\u2714", "\u00a79B \u00a7fBlue: \u00a7a\u2714", "\u00a7eY \u00a7fYellow: \u00a7a\u2714",
                              "\u00a7aG \u00a7fGreen: \u00a7a\u2714", "\u00a7ewww.hypixel.net").enter(Worlds.HOST);
                }
                w.tick(frame);
                if (tick < 460) {
                    blue.moveTo(-5.3, 64.0, -5.3, 45.0f, 0.0f);
                    far.moveTo(40.0, 64.0, 40.0, 0.0f, 0.0f);
                    far.serverPosX = 0; // the position the server sent last is far behind the drawn one
                    // The cheater cheats until the alerts came: how much evidence a second gives depends on
                    // the machine.
                    cheat.sprinting = cheat.usingItem = cheat.blocking = tick >= 200 && tick < 290;
                }
                switch (tick) {
                case 60:
                    blue.hurtTime = 10;
                    break;
                case 70:
                    blue.hurtTime = 0;
                    break;
                case 340: type(mc, "/vigil ProbeCheat"); break;
                case 344: enter(); break;
                case 358: move(784, 138); break;
                case 360: case 364: button(true, 784, 138); break; // Report asks first, and within 3 s runs /wdr
                case 362: case 366: button(false, 784, 138); break;
                case 380: case 400: case 420: escape(mc); break;
                case 430:
                    w.chat("\u00a7e\u00a7l1st Killer \u00a77- \u00a7cProbeSelf\u00a77 - 3");
                    break;
                case 440: key(VK_SHIFT, RSHIFT_SCAN); break;
                case 460: // the server moves the player on while the menu is open
                    w = new Worlds(mc);
                    w.self(null).floor(4).add(Worlds.profile("ProbeOther"), 0, null, 60);
                    w.sidebar("HYPIXEL", "Lobby: 5").enter(Worlds.HOST);
                    break;
                case 480: case 500: case 520: escape(mc); break;
                case 545: type(mc, "/wdr ProbeBlue   "); break; // what a click on the reminder writes: Vigil sends it
                default:
                }
            }
        };
    }
}
