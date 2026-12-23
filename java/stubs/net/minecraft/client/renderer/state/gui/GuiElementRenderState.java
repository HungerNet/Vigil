package net.minecraft.client.renderer.state.gui;

import com.mojang.blaze3d.pipeline.RenderPipeline;
import com.mojang.blaze3d.vertex.VertexConsumer;
import net.minecraft.client.gui.navigation.ScreenRectangle;
import net.minecraft.client.gui.render.TextureSetup;

// Compile-time stub. The real class is provided by the game at runtime.
public interface GuiElementRenderState extends ScreenArea {
    void buildVertices(VertexConsumer out);

    RenderPipeline pipeline();

    TextureSetup textureSetup();

    ScreenRectangle scissorArea();
}
