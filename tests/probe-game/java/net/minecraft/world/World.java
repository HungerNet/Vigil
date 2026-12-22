// Stand-in (P9_PLAN.md §4.4): MCP names and signatures of the members Vigil binds.
package net.minecraft.world;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import net.minecraft.block.Block;
import net.minecraft.block.state.IBlockState;
import net.minecraft.entity.Entity;
import net.minecraft.entity.player.EntityPlayer;
import net.minecraft.scoreboard.Scoreboard;
import net.minecraft.util.BlockPos;

public class World {
    public final List<EntityPlayer> playerEntities = new ArrayList<EntityPlayer>();
    public final List<Entity> loadedEntityList = new ArrayList<Entity>();
    private final Scoreboard scoreboard = new Scoreboard();
    public final Map<Long, Integer> blocks = new HashMap<Long, Integer>();

    public IBlockState getBlockState(BlockPos pos) {
        Integer id = blocks.get(key(pos.x, pos.y, pos.z));
        final Block block = new Block(id == null ? 0 : id);
        return new IBlockState() {
            public Block getBlock() {
                return block;
            }
        };
    }

    public static long key(int x, int y, int z) {
        return ((long) x & 0x3FFFFFF) << 38 | ((long) y & 0xFFF) << 26 | ((long) z & 0x3FFFFFF);
    }

    public Scoreboard getScoreboard() {
        return scoreboard;
    }

    public void spawn(Entity e) {
        e.worldObj = this;
        loadedEntityList.add(e);
        if (e instanceof EntityPlayer) playerEntities.add((EntityPlayer) e);
    }

    public void remove(Entity e) {
        e.isDead = true;
        loadedEntityList.remove(e);
        playerEntities.remove(e);
    }
}
