// Stand-in (P9_PLAN.md §4.4): MCP names and signatures of the members Vigil binds.
package net.minecraft.entity;

import net.minecraft.entity.player.EntityPlayer;
import net.minecraft.scoreboard.Scoreboard;
import net.minecraft.util.AxisAlignedBB;
import net.minecraft.util.ChatComponentText;
import net.minecraft.util.IChatComponent;
import net.minecraft.world.World;

public class Entity {
    private static int nextEntityID;
    public int entityId = ++nextEntityID;
    public int ticksExisted;
    public double posX, posY, posZ, lastTickPosX, lastTickPosY, lastTickPosZ;
    public int serverPosX, serverPosY, serverPosZ;
    public float rotationYaw, rotationPitch;
    public boolean onGround = true, isDead, isInWeb;
    public float width = 0.6f, height = 1.8f;
    public World worldObj;
    public boolean sprinting, sneaking, invisible, riding, inWater, inLava, burning;
    private final DataWatcher dataWatcher = new DataWatcher();

    public boolean isSprinting() {
        return sprinting;
    }

    public boolean isSneaking() {
        return sneaking;
    }

    public boolean isInvisible() {
        return invisible;
    }

    public boolean isInvisibleToPlayer(EntityPlayer player) {
        return invisible;
    }

    public boolean isRiding() {
        return riding;
    }

    public boolean isInWater() {
        return inWater;
    }

    public boolean isInLava() {
        return inLava;
    }

    public boolean isBurning() {
        return burning;
    }

    public DataWatcher getDataWatcher() {
        return dataWatcher;
    }

    public AxisAlignedBB getEntityBoundingBox() {
        double w = width / 2.0;
        return new AxisAlignedBB(posX - w, posY, posZ - w, posX + w, posY + height, posZ + w);
    }

    public float getCollisionBorderSize() {
        return 0.1f;
    }

    public Scoreboard getWorldScoreboard() {
        if (vigilprobe.Faults.nullAt("scoreboard-null")) {
            return null;
        }
        return worldObj == null ? null : worldObj.getScoreboard();
    }

    public String getName() {
        return "entity";
    }

    public IChatComponent getDisplayName() {
        return new ChatComponentText(getName());
    }

    /** Moves the entity as one tick does. */
    public void moveTo(double x, double y, double z, float yaw, float pitch) {
        lastTickPosX = posX;
        lastTickPosY = posY;
        lastTickPosZ = posZ;
        posX = x;
        posY = y;
        posZ = z;
        serverPosX = (int) Math.floor(x * 32.0);
        serverPosY = (int) Math.floor(y * 32.0);
        serverPosZ = (int) Math.floor(z * 32.0);
        rotationYaw = yaw;
        rotationPitch = pitch;
        ++ticksExisted;
    }
}
