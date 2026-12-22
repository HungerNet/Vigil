// Stand-in (P9_PLAN.md §4.4): MCP names and signatures of the members Vigil binds.
package net.minecraft.client.gui.inventory;

import net.minecraft.client.gui.GuiScreen;
import net.minecraft.inventory.Container;
import net.minecraft.inventory.Slot;

public class GuiContainer extends GuiScreen {
    public Container inventorySlots;
    protected Slot theSlot;

    public GuiContainer(Container container) {
        inventorySlots = container;
    }

    public void hover(int slot) {
        theSlot = slot < 0 ? null : new Slot(slot);
    }
}
