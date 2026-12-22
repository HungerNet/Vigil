// Stand-in (P9_PLAN.md §4.4): MCP names and signatures of the members Vigil binds.
package net.minecraft.item;

public class ItemStack {
    private final Item item;
    private final String displayName;

    public ItemStack(Item item, String displayName) {
        this.item = item;
        this.displayName = displayName;
    }

    public Item getItem() {
        return item;
    }

    public String getDisplayName() {
        return displayName;
    }
}
