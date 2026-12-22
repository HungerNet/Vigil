// Stand-in (P9_PLAN.md §4.4): MCP names and signatures of the members Vigil binds.
package net.minecraft.client.renderer.texture;

import net.minecraft.util.ResourceLocation;

public class TextureManager {
    /** A texture name per skin; a skin whose name ends in "green" is still downloading. */
    public ITextureObject getTexture(ResourceLocation location) {
        String path = location.getResourcePath();
        if (path.endsWith("green")) return null;
        final int id = 4096 + (path.hashCode() & 0xFFF);
        return new ITextureObject() {
            public int getGlTextureId() {
                return id;
            }
        };
    }
}
