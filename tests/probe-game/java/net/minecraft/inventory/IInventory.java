// Stand-in: MCP names and signatures of the members Vigil binds.
package net.minecraft.inventory;

import net.minecraft.item.ItemStack;

public interface IInventory {
    ItemStack getStackInSlot(int index);
}
