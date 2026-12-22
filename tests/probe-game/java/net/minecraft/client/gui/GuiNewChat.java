// Stand-in (P9_PLAN.md §4.4): MCP names and signatures of the members Vigil binds.
package net.minecraft.client.gui;

import java.util.ArrayList;
import java.util.List;
import net.minecraft.util.ChatComponentText;
import net.minecraft.util.IChatComponent;
import vigilprobe.Probe;

public class GuiNewChat {
    private final List<ChatLine> chatLines = new ArrayList<ChatLine>();

    public void printChatMessage(IChatComponent component) {
        vigilprobe.Faults.throwAt("chat-throws");
        Probe.event("chat " + component.getUnformattedText());
        String click = component instanceof ChatComponentText ? ((ChatComponentText) component).click : null;
        if (click != null) Probe.event("chat-click " + click);
        chatLines.add(0, new ChatLine(component));
    }

    public void addToSentMessages(String message) {
        Probe.event("sent-history " + message);
    }

    /** A line the server sent, as it reaches the chat GUI. */
    public void receive(String text) {
        chatLines.add(0, new ChatLine(new ChatComponentText(text)));
    }
}
