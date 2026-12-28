// Stand-in: MCP names and signatures of the members Vigil binds.
package net.minecraft.client.gui;

public class GuiIngame {
    private final GuiNewChat persistantChatGUI = new GuiNewChat();

    public GuiNewChat getChatGUI() {
        return persistantChatGUI;
    }
}
