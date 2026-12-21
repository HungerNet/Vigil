// Stand-in (P9_PLAN.md §4.4): MCP names and signatures of the members Vigil binds.
package net.minecraft.client.audio;

import vigilprobe.Probe;

public class SoundHandler {
    public void playSound(ISound sound) {
        Probe.event("sound " + sound.getSoundLocation() + " " + sound.getPitch());
    }
}
