// Stand-in (P9_PLAN.md §4.4): MCP names and signatures of the members Vigil binds.
package net.minecraft.util;

public class ResourceLocation {
    private final String path;

    public ResourceLocation(String path) {
        this.path = path;
    }

    public String getResourcePath() {
        return path;
    }

    public String toString() {
        return "minecraft:" + path;
    }
}
