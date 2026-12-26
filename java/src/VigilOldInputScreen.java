import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiScreen;
import org.lwjgl.input.Keyboard;
import org.lwjgl.input.Mouse;
import org.lwjgl.opengl.Display;

// VigilMenuScreen for Minecraft 1.8.9 where Vigil has no hook of the window: what VigilInputScreen is in the later versions. The game asks its
// open screen to look at each thing that LWJGL 2 has to tell of the keyboard and the mouse; places are pixels of the window, from the top.
public final class VigilOldInputScreen extends GuiScreen {
    private static final int KEY_UP = 0;
    private static final int KEY_DOWN = 1;
    private static final int TEXT = 2;
    private static final int BUTTON_UP = 3;
    private static final int BUTTON_DOWN = 4;
    private static final int MOVED = 5;
    private static final int WHEEL = 6;

    private static final int SHIFT = 1;
    private static final int CTRL = 2;
    private static final int COMMAND = 8;

    // As VigilMenuOverScreen has it.
    private GuiScreen behind = Minecraft.getMinecraft().currentScreen;
    private boolean open;

    public VigilOldInputScreen() {
        super();
    }

    @Override
    public void setWorldAndResolution(Minecraft game, int width, int height) {
        super.setWorldAndResolution(game, width, height);
        if (open && behind != null && game.theWorld == null) {
            behind.setWorldAndResolution(game, width, height); // the window has another size now
        }
        open = true;
    }

    @Override
    public void drawScreen(int mouseX, int mouseY, float partialTicks) {
        if (behind != null && Minecraft.getMinecraft().theWorld == null) {
            try {
                behind.drawScreen(-1, -1, partialTicks);
            } catch (RuntimeException e) {
                behind = null; // it may rely on being the open one
            }
        }
    }

    @Override
    public void initGui() {
        Keyboard.enableRepeatEvents(true);
    }

    @Override
    public void onGuiClosed() {
        Keyboard.enableRepeatEvents(false);
    }

    @Override
    public void handleKeyboardInput() {
        boolean down = Keyboard.getEventKeyState();
        int key = Keyboard.getEventKey();
        char typed = Keyboard.getEventCharacter();
        int modifiers = modifiers();
        if (key != 0) {
            nativeInput(down ? KEY_DOWN : KEY_UP, key, modifiers, 0, 0);
        }
        // Together with Ctrl a key is a command, not text.
        if (down && typed >= ' ' && typed != 127 && (modifiers & (CTRL | COMMAND)) == 0) {
            nativeInput(TEXT, typed, modifiers, 0, 0);
        }
    }

    @Override
    public void handleMouseInput() {
        int x = Mouse.getEventX();
        int y = Display.getHeight() - Mouse.getEventY() - 1;
        int button = Mouse.getEventButton();
        int turned = Mouse.getEventDWheel();
        if (button >= 0) {
            nativeInput(Mouse.getEventButtonState() ? BUTTON_DOWN : BUTTON_UP, button, 0, x, y);
        } else {
            nativeInput(MOVED, 0, 0, x, y);
        }
        if (turned != 0) {
            nativeInput(WHEEL, 0, 0, 0, turned > 0 ? 1 : -1);
        }
    }

    private static int modifiers() {
        return (either(42, 54) ? SHIFT : 0) | (either(29, 157) ? CTRL : 0) | (either(219, 220) ? COMMAND : 0);
    }

    private static boolean either(int left, int right) {
        return Keyboard.isKeyDown(left) || Keyboard.isKeyDown(right);
    }

    private static native void nativeInput(int what, int number, int modifiers, double x, double y);
}
