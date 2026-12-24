package net.minecraft.client.gui.screens.inventory;

import net.minecraft.client.gui.components.inventory.SlotWidget;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.network.chat.Component;
import net.minecraft.world.inventory.AbstractContainerMenu;
import net.minecraft.world.inventory.ClickType;
import net.minecraft.world.inventory.Slot;

// Compile-time stub. The real class is provided by the game at runtime.
public abstract class AbstractContainerScreen extends Screen {
    protected AbstractContainerScreen(Component title) {
        super(title);
    }

    public AbstractContainerMenu getMenu() {
        return null;
    }

    // Before 26.4.
    protected void slotClicked(Slot slot, int number, int button, ClickType kind) {
    }

    // Since 26.4.
    protected void slotClicked(SlotWidget slot, int number, int button, ClickType kind) {
    }
}
