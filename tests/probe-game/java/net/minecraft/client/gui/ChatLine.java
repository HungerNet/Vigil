// Stand-in (P9_PLAN.md §4.4): MCP names and signatures of the members Vigil binds.
package net.minecraft.client.gui;

import net.minecraft.util.IChatComponent;

public class ChatLine {
    private final IChatComponent component;

    public ChatLine(IChatComponent component) {
        this.component = component;
    }

    public IChatComponent getChatComponent() {
        return component;
    }
}
