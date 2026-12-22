// Stand-in (P9_PLAN.md §4.4): MCP names and signatures of the members Vigil binds.
package net.minecraft.item;

public class Item {
    private final int id;

    public Item(int id) {
        this.id = id;
    }

    public static int getIdFromItem(Item item) {
        return item == null ? 0 : item.id;
    }
}
