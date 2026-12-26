package net.minecraft.client;

import net.minecraft.client.gui.GuiScreen;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.multiplayer.WorldClient;

// Compile-time stub. The real class is provided by the game at runtime.
public class Minecraft {
    // 1.8.9
    public GuiScreen currentScreen;
    public WorldClient theWorld;

    public static Minecraft getMinecraft() {
        return null;
    }

    // 1.21.11 and later
    public ClientLevel level;

    public static Minecraft getInstance() {
        return null;
    }
}

