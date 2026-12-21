// The probe's scripts: what the scripted world does on each tick (P9_PLAN.md §4.4).
package vigilprobe;

import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiChat;
import net.minecraft.client.gui.inventory.GuiChest;
import net.minecraft.inventory.IInventory;
import net.minecraft.item.Item;
import net.minecraft.item.ItemStack;

abstract class Script {
    final int ticks;

    Script(int ticks) {
        this.ticks = ticks;
    }

    abstract void tick(Minecraft mc, int tick);

    static final int WM_KEYDOWN = 0x100, WM_KEYUP = 0x101, WM_LBUTTONDOWN = 0x201, WM_LBUTTONUP = 0x202;
    static final int VK_SHIFT = 0x10, RSHIFT_SCAN = 0x36, VK_ESCAPE = 0x1B, ESCAPE_SCAN = 0x01;

    /** A key press and release, as Windows posts them (repeat count 1, the scan code, the transition bits). */
    static void key(int vk, int scan) {
        Host.send(WM_KEYDOWN, vk, 1L | ((long) scan << 16));
        Host.send(WM_KEYUP, vk, 1L | ((long) scan << 16) | (3L << 30));
    }

    /** A left click at client coordinates (x, y). */
    static void click(int x, int y) {
        long pos = (x & 0xFFFFL) | ((long) (y & 0xFFFF) << 16);
        Host.send(WM_LBUTTONDOWN, 1, pos);
        Host.send(WM_LBUTTONUP, 0, pos);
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
        return null;
    }
}
