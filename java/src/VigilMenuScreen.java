import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiScreen;

// Concrete host screen that lets Minecraft release player input while Vigil's native UI is open.
public class VigilMenuScreen extends GuiScreen {
    // The screen that was open. Without a world it is still drawn, behind Vigil's menu: there would be nothing else.
    private GuiScreen behind = Minecraft.getMinecraft().currentScreen;
    private boolean open;

    public VigilMenuScreen() {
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
