import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.network.chat.Component;

// VigilMenuScreen for Minecraft 1.21.11 and later: the game lets go of the mouse while it is open.
public class VigilModernScreen extends Screen {
    public VigilModernScreen() {
        super(Component.literal("Vigil"));
    }

    // The game would blur and darken the world behind it; Vigil's menu draws its own background.
    @Override
    public void renderBackground(GuiGraphics graphics, int mouseX, int mouseY, float partialTick) {
    }

    // The same since 26.4.
    @Override
    public void extractBackground(GuiGraphics graphics) {
    }
}
