import net.minecraft.client.Minecraft;
import net.minecraft.client.Options;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.client.gui.components.toasts.ToastManager;

// Minecraft 26 and later, where it does not draw with OpenGL: takes the place of the game's notes in the corner, which are the last
// part of the interface that the game collects for a frame. Vigil adds its own after them.
public final class VigilToasts extends ToastManager {
    public VigilToasts(Minecraft game, Options options) {
        super(game, options);
    }

    @Override
    public void extractRenderState(GuiGraphics graphics) {
        super.extractRenderState(graphics);
        nativeDraw(graphics);
    }

    private static native void nativeDraw(Object graphics);
}
