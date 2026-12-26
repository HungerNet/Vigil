import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.network.chat.Component;

// VigilMenuScreen for Minecraft 1.21.11 and later: the game lets go of the mouse while it is open.
public class VigilModernScreen extends Screen {
    public VigilModernScreen() {
        super(Component.literal("Vigil"));
    }

    // The game would blur and darken the world behind it; Vigil's menu draws its own background. Without a world there is nothing behind it (the
    // main menu is not drawn any more): then the game draws what is behind all of its menus.
    @Override
    public void renderBackground(GuiGraphics graphics, int mouseX, int mouseY, float partialTick) {
        if (Minecraft.getInstance().level == null) {
            super.renderBackground(graphics, mouseX, mouseY, partialTick);
        }
    }

    // The same since 26.4.
    @Override
    public void extractBackground(GuiGraphics graphics) {
        if (Minecraft.getInstance().level == null) {
            super.extractBackground(graphics);
        }
    }
}
