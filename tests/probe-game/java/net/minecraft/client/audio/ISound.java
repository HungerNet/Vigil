// Stand-in: MCP names and signatures of the members Vigil binds.
package net.minecraft.client.audio;

import net.minecraft.util.ResourceLocation;

public interface ISound {
    ResourceLocation getSoundLocation();

    float getPitch();
}
