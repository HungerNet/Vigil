// Stand-in (P9_PLAN.md §4.4): MCP names and signatures of the members Vigil binds.
package net.minecraft.entity.player;

import com.mojang.authlib.GameProfile;
import net.minecraft.entity.EntityLivingBase;
import net.minecraft.item.ItemStack;
import net.minecraft.scoreboard.ScorePlayerTeam;
import net.minecraft.util.ChatComponentText;
import net.minecraft.util.IChatComponent;
import net.minecraft.world.World;

public class EntityPlayer extends EntityLivingBase {
    private final GameProfile gameProfile;
    public boolean usingItem, blocking;
    public ItemStack heldItem;

    public EntityPlayer(World world, GameProfile profile) {
        worldObj = world;
        gameProfile = profile;
    }

    public GameProfile getGameProfile() {
        return gameProfile;
    }

    public boolean isUsingItem() {
        return usingItem;
    }

    public boolean isBlocking() {
        return blocking;
    }

    public ItemStack getHeldItem() {
        return heldItem;
    }

    public String getName() {
        return gameProfile.getName();
    }

    public IChatComponent getDisplayName() {
        return new ChatComponentText(ScorePlayerTeam.formatPlayerName(getTeam(), getName()));
    }
}
