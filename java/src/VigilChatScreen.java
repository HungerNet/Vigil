import net.minecraft.client.gui.screens.ChatScreen;

// The chat of Minecraft 1.21.11 and later where Vigil has no hook of the window (vigil-runtime's game/modern/input.rs): it is the game's, but for
// what is entered as /vigil, which Vigil takes and no server sees.
public final class VigilChatScreen extends ChatScreen {
    public VigilChatScreen(String text, boolean draft) {
        super(text, draft);
    }

    @Override
    public void handleChatInput(String text, boolean remember) {
        if (!nativeChat(text)) {
            super.handleChatInput(text, remember);
        }
    }

    private static native boolean nativeChat(String text);
}
