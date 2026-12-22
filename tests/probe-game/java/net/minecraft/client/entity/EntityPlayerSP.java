// Stand-in (P9_PLAN.md §4.4): MCP names and signatures of the members Vigil binds.
package net.minecraft.client.entity;

import com.mojang.authlib.GameProfile;
import net.minecraft.world.World;
import vigilprobe.Probe;

public class EntityPlayerSP extends AbstractClientPlayer {
    public EntityPlayerSP(World world, GameProfile profile) {
        super(world, profile);
    }

    public void sendChatMessage(String message) {
        vigilprobe.Faults.throwAt("send-throws");
        Probe.event("send " + message);
    }
}
