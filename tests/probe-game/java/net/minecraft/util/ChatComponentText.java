// Stand-in (P9_PLAN.md §4.4): MCP names and signatures of the members Vigil binds.
package net.minecraft.util;

public class ChatComponentText implements IChatComponent {
    private final String text;
    /** What a click does ("run_command /wdr Name"), or null; the probe's own record. */
    public final String click;

    public ChatComponentText(String text) {
        this(text, null);
    }

    ChatComponentText(String text, String click) {
        this.text = text;
        this.click = click;
    }

    public String getFormattedText() {
        return text + "\u00a7r";
    }

    public String getUnformattedText() {
        return text.replaceAll("\u00a7.", "");
    }
}
