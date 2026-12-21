// Stand-in (P9_PLAN.md §4.4): MCP names and signatures of the members Vigil binds.
package net.minecraft.client.gui;

public class GuiChat extends GuiScreen {
    protected GuiTextField inputField = new GuiTextField();

    public GuiChat(String text) {
        inputField.setText(text);
    }
}
