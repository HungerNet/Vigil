// Stand-in (P9_PLAN.md §4.4): MCP names and signatures of the members Vigil binds.
package net.minecraft.inventory;

import net.minecraft.item.ItemStack;

public interface IInventory {
    ItemStack getStackInSlot(int index);
}
