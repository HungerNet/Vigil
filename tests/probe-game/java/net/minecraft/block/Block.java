// Stand-in (P9_PLAN.md §4.4): MCP names and signatures of the members Vigil binds.
package net.minecraft.block;

public class Block {
    private final int id;

    public Block(int id) {
        this.id = id;
    }

    public static int getIdFromBlock(Block block) {
        return block == null ? 0 : block.id;
    }
}
