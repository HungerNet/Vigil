// Stand-in (P9_PLAN.md §4.4): MCP names and signatures of the members Vigil binds.
package net.minecraft.client.entity;

import com.mojang.authlib.GameProfile;
import net.minecraft.client.Minecraft;
import net.minecraft.client.network.NetHandlerPlayClient;
import net.minecraft.client.network.NetworkPlayerInfo;
import net.minecraft.entity.player.EntityPlayer;
import net.minecraft.util.ResourceLocation;
import net.minecraft.world.World;

public class AbstractClientPlayer extends EntityPlayer {
    public AbstractClientPlayer(World world, GameProfile profile) {
        super(world, profile);
    }

    public NetworkPlayerInfo getPlayerInfo() {
        NetHandlerPlayClient nh = Minecraft.getMinecraft().getNetHandler();
        return nh == null ? null : nh.getPlayerInfo(getGameProfile().getId());
    }

    public ResourceLocation getLocationSkin() {
        return new ResourceLocation("skins/" + getName().toLowerCase());
    }
}
