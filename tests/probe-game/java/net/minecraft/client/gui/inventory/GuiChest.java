// Stand-in (P9_PLAN.md §4.4): MCP names and signatures of the members Vigil binds.
package net.minecraft.client.gui.inventory;

import net.minecraft.inventory.Container;
import net.minecraft.inventory.IInventory;

public class GuiChest extends GuiContainer {
    private IInventory lowerChestInventory;

    public GuiChest(int windowId, IInventory lower) {
        super(new Container(windowId));
        lowerChestInventory = lower;
    }
}
