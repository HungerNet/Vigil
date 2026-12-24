import net.minecraft.client.gui.GuiChat;

// The chat of Minecraft 1.8.9 where Vigil has no hook of the window: what VigilChatScreen is in the later versions. No server sees /vigil.
public final class VigilOldChatScreen extends GuiChat {
    public VigilOldChatScreen(String typed) {
        super(typed);
    }

    @Override
    public void sendChatMessage(String entered, boolean remember) {
        if (!nativeChat(entered)) {
            super.sendChatMessage(entered, remember);
        }
    }

    private static native boolean nativeChat(String entered);
}
