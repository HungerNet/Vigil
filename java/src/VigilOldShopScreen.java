import java.io.IOException;
import net.minecraft.client.gui.inventory.GuiChest;
import net.minecraft.inventory.ContainerChest;
import net.minecraft.inventory.IInventory;
import net.minecraft.inventory.Slot;

// The shop's chest in Minecraft 1.8.9 where Vigil has no hook of the window (vigil-runtime's game/hookless.rs): it is the game's, but for what
// the left button does while Fast Buy has the Quick Buy page: a press buys, letting go does nothing.
public final class VigilOldShopScreen extends GuiChest {
    private static final int LEFT = 0;
    private static final int MIDDLE = 2;
    // The game's number for the middle click's kind.
    private static final int CLONE = 3;

    private static final int NONE = 0;
    private static final int PRESSED = 1;
    private static final int RELEASED = 2;

    // What the mouse is doing right now: the game's keys (dropping, swapping) use the same numbers as its buttons.
    private int mouse;

    public VigilOldShopScreen(GuiChest chest, IInventory player) {
        super(player, ((ContainerChest) chest.inventorySlots).getLowerChestInventory());
        // The server knows this one by its number.
        inventorySlots = chest.inventorySlots;
    }

    @Override
    protected void mouseClicked(int x, int y, int button) throws IOException {
        mouse = PRESSED;
        super.mouseClicked(x, y, button);
        mouse = NONE;
    }

    @Override
    protected void mouseReleased(int x, int y, int button) {
        mouse = RELEASED;
        super.mouseReleased(x, y, button);
        mouse = NONE;
    }

    @Override
    protected void handleMouseClick(Slot slot, int number, int button, int kind) {
        if (mouse == NONE || button != LEFT || !nativeShop(-1)) {
            super.handleMouseClick(slot, number, button, kind);
        } else if (mouse == PRESSED && slot != null && nativeShop(number)) {
            super.handleMouseClick(slot, number, MIDDLE, CLONE);
        }
    }

    // Whether Fast Buy has the page that is open; with a place of the chest: that this one is being bought.
    private static native boolean nativeShop(int number);
}
