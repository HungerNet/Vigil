// Stand-in (P9_PLAN.md §4.4): the world renderer; Vigil replaces it with its subclass.
package net.minecraft.client.renderer;

import net.minecraft.client.Minecraft;
import net.minecraft.client.renderer.culling.ICamera;
import net.minecraft.entity.Entity;
import net.minecraft.util.AxisAlignedBB;

public class RenderGlobal {
    private final Minecraft mc;

    public RenderGlobal(Minecraft mc) {
        this.mc = mc;
    }

    /** Draws as vanilla does while the probe captures the world pass (V13); otherwise nothing. */
    public static void drawOutlinedBoundingBox(AxisAlignedBB box, int red, int green, int blue, int alpha) {
        if (vigilprobe.Probe.glDrawing) {
            vigilprobe.Host.drawOutlinedBox(box.minX, box.minY, box.minZ, box.maxX, box.maxY, box.maxZ, red, green, blue, alpha);
        }
    }

    public void renderEntities(Entity renderViewEntity, ICamera camera, float partialTicks) {
    }
}
