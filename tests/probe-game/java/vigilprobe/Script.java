// The probe's scripts: what the scripted world does on each tick (P9_PLAN.md §4.4).
package vigilprobe;

import net.minecraft.client.Minecraft;

abstract class Script {
    final int ticks;

    Script(int ticks) {
        this.ticks = ticks;
    }

    abstract void tick(Minecraft mc, int tick);

    static Script named(String name) {
        if (name.equals("idle")) {
            return new Script(120) {
                void tick(Minecraft mc, int tick) {
                }
            };
        }
        return null;
    }
}
