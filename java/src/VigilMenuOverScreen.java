import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiScreen;

// VigilMenuScreen for when it opens over another screen of the game's.
public final class VigilMenuOverScreen extends GuiScreen {
    // That screen. Without a world it is still drawn, behind Vigil's menu: there would be nothing else.
    private GuiScreen behind = Minecraft.getMinecraft().currentScreen;
    private boolean open;

    public VigilMenuOverScreen() {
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
}
