// Stand-in (P9_PLAN.md §4.4): MCP names and signatures of the members Vigil binds.
package net.minecraft.util;

public class ChatComponentText implements IChatComponent {
    private final String text;

    public ChatComponentText(String text) {
        this.text = text;
    }

    public String getFormattedText() {
        return text + "\u00a7r";
    }

    public String getUnformattedText() {
        return text.replaceAll("\u00a7.", "");
    }
}
