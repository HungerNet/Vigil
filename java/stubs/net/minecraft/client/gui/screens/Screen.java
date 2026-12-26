package net.minecraft.client.gui.screens;

import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.client.input.CharacterEvent;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.client.input.MouseButtonEvent;
import net.minecraft.network.chat.Component;

// Compile-time stub. The real class is provided by the game at runtime.
public abstract class Screen {
    protected Screen(Component title) {
    }

    public Component getTitle() {
        return null;
    }

    public void renderBackground(GuiGraphics graphics, int mouseX, int mouseY, float partialTick) {
    }

    public void extractBackground(GuiGraphics graphics) {
    }

    protected void renderPanorama(GuiGraphics graphics, float partialTick) {
    }

    protected void extractPanorama(GuiGraphics graphics) {
    }

    public boolean keyPressed(KeyEvent event) {
        return false;
    }

    public boolean keyReleased(KeyEvent event) {
        return false;
    }

    public boolean charTyped(CharacterEvent event) {
        return false;
    }

    public boolean mouseClicked(MouseButtonEvent event, boolean twice) {
        return false;
    }

    public boolean mouseReleased(MouseButtonEvent event) {
        return false;
    }

    public boolean mouseDragged(MouseButtonEvent event, double byX, double byY) {
        return false;
    }

    public void mouseMoved(double x, double y) {
    }

    public boolean mouseScrolled(double x, double y, double sideways, double upwards) {
        return false;
    }
}
