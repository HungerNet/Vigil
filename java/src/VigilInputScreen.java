import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.input.CharacterEvent;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.client.input.MouseButtonEvent;
import net.minecraft.network.chat.Component;

// VigilModernScreen for Minecraft 1.21.11 and later where Vigil has no hook of the window (vigil-runtime's game/modern/input.rs): what the
// game tells its open screen of keys, text and the mouse goes to Vigil's menu. Nothing of it is the game's any more.
public final class VigilInputScreen extends Screen {
    private static final int KEY_UP = 0;
    private static final int KEY_DOWN = 1;
    private static final int TEXT = 2;
    private static final int BUTTON_UP = 3;
    private static final int BUTTON_DOWN = 4;
    private static final int MOVED = 5;
    private static final int WHEEL = 6;

    public VigilInputScreen() {
        super(Component.literal("Vigil"));
    }

    // As VigilModernScreen's.
    @Override
    public void renderBackground(GuiGraphics graphics, int mouseX, int mouseY, float partialTick) {
        if (Minecraft.getInstance().level == null) {
            super.renderBackground(graphics, mouseX, mouseY, partialTick);
        }
    }

    @Override
    public void extractBackground(GuiGraphics graphics) {
        if (Minecraft.getInstance().level == null) {
            super.extractBackground(graphics);
        }
    }

    @Override
    public boolean keyPressed(KeyEvent event) {
        nativeInput(KEY_DOWN, event.key(), event.modifiers(), 0, 0);
        return true;
    }

    @Override
    public boolean keyReleased(KeyEvent event) {
        nativeInput(KEY_UP, event.key(), event.modifiers(), 0, 0);
        return true;
    }

    @Override
    public boolean charTyped(CharacterEvent event) {
        nativeInput(TEXT, event.codepoint(), 0, 0, 0);
        return true;
    }

    @Override
    public boolean mouseClicked(MouseButtonEvent event, boolean twice) {
        nativeInput(BUTTON_DOWN, event.button(), 0, event.x(), event.y());
        return true;
    }

    @Override
    public boolean mouseReleased(MouseButtonEvent event) {
        nativeInput(BUTTON_UP, event.button(), 0, event.x(), event.y());
        return true;
    }

    // (`mouseMoved` comes too.)
    @Override
    public boolean mouseDragged(MouseButtonEvent event, double byX, double byY) {
        return true;
    }

    @Override
    public void mouseMoved(double x, double y) {
        nativeInput(MOVED, 0, 0, x, y);
    }

    @Override
    public boolean mouseScrolled(double x, double y, double sideways, double upwards) {
        nativeInput(WHEEL, 0, 0, sideways, upwards);
        return true;
    }

    // Places are in units of the game's interface.
    private static native void nativeInput(int what, int number, int modifiers, double x, double y);
}
