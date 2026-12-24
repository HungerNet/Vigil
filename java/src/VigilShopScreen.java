import net.minecraft.client.gui.components.inventory.SlotWidget;
import net.minecraft.client.gui.screens.inventory.ContainerScreen;
import net.minecraft.client.input.MouseButtonEvent;
import net.minecraft.world.entity.player.Inventory;
import net.minecraft.world.inventory.ChestMenu;
import net.minecraft.world.inventory.ClickType;
import net.minecraft.world.inventory.Slot;

// The shop's chest in Minecraft 1.21.11 and later where Vigil has no hook of the window (vigil-runtime's game/modern/shop.rs): it is the game's,
// but for what the left button does while Fast Buy has the Quick Buy page: a press buys, letting go does nothing.
public final class VigilShopScreen extends ContainerScreen {
    private static final int LEFT = 0;
    private static final int MIDDLE = 2;

    private static final int NONE = 0;
    private static final int PRESSED = 1;
    private static final int RELEASED = 2;

    // What the mouse is doing right now: the game's keys (dropping, swapping) use the same numbers as its buttons.
    private int mouse;

    public VigilShopScreen(ContainerScreen chest, Inventory inventory) {
        super((ChestMenu) chest.getMenu(), inventory, chest.getTitle());
    }

    @Override
    public boolean mouseClicked(MouseButtonEvent event, boolean twice) {
        mouse = PRESSED;
        boolean taken = super.mouseClicked(event, twice);
        mouse = NONE;
        return taken;
    }

    @Override
    public boolean mouseReleased(MouseButtonEvent event) {
        mouse = RELEASED;
        boolean taken = super.mouseReleased(event);
        mouse = NONE;
        return taken;
    }

    @Override
    protected void slotClicked(Slot slot, int number, int button, ClickType kind) {
        if (!isVigils(button)) {
            super.slotClicked(slot, number, button, kind);
        } else if (buys(slot, number)) {
            super.slotClicked(slot, number, MIDDLE, ClickType.CLONE);
        }
    }

    // Since 26.4 the game's own is this one.
    @Override
    protected void slotClicked(SlotWidget slot, int number, int button, ClickType kind) {
        if (!isVigils(button)) {
            super.slotClicked(slot, number, button, kind);
        } else if (buys(slot, number)) {
            super.slotClicked(slot, number, MIDDLE, ClickType.CLONE);
        }
    }

    private boolean isVigils(int button) {
        return mouse != NONE && button == LEFT && nativeShop(-1);
    }

    private boolean buys(Object slot, int number) {
        return mouse == PRESSED && slot != null && nativeShop(number);
    }

    // Whether Fast Buy has the page that is open; with a place of the chest: that this one is being bought.
    private static native boolean nativeShop(int number);
}
