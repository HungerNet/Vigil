// Stand-in (P9_PLAN.md §4.4): MCP names and signatures of the members Vigil binds.
package net.minecraft.client.renderer.entity;

import net.minecraft.entity.Entity;
import net.minecraft.world.World;

public class RenderManager {
    /** renderPosX/Y/Z: Vigil binds them by their obfuscated names only (world_render.cpp). */
    public double o, p, q;
    public float playerViewX, playerViewY;
    public World worldObj;

    public void renderDebugBoundingBox(Entity entity, double x, double y, double z, float yaw, float partialTicks) {
    }
}
