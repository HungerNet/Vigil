// Stand-in (P9_PLAN.md §4.4): MCP names and signatures of the members Vigil binds.
package net.minecraft.client.entity;

import com.mojang.authlib.GameProfile;
import net.minecraft.world.World;

public class EntityOtherPlayerMP extends AbstractClientPlayer {
    public double otherPlayerMPPitch;

    public EntityOtherPlayerMP(World world, GameProfile profile) {
        super(world, profile);
    }
}
