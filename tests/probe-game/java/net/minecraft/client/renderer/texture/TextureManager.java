// Stand-in (P9_PLAN.md §4.4): MCP names and signatures of the members Vigil binds.
package net.minecraft.client.renderer.texture;

import net.minecraft.util.ResourceLocation;

public class TextureManager {
    /** Skins are not loaded in the probe: every lookup misses, as for a skin still downloading. */
    public ITextureObject getTexture(ResourceLocation location) {
        return null;
    }
}
