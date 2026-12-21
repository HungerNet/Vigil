// Stand-in (P9_PLAN.md §4.4): the world renderer; Vigil replaces it with its subclass.
package net.minecraft.client.renderer;

import net.minecraft.client.Minecraft;
import net.minecraft.client.renderer.culling.ICamera;
import net.minecraft.entity.Entity;

public class RenderGlobal {
    private final Minecraft mc;

    public RenderGlobal(Minecraft mc) {
        this.mc = mc;
    }

    public void renderEntities(Entity renderViewEntity, ICamera camera, float partialTicks) {
    }
}
