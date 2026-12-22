// Stand-in (P9_PLAN.md §4.4): MCP names and signatures of the members Vigil binds.
package net.minecraft.client.audio;

import net.minecraft.util.ResourceLocation;

public class PositionedSoundRecord implements ISound {
    private final ResourceLocation location;
    private final float pitch;

    private PositionedSoundRecord(ResourceLocation location, float pitch) {
        this.location = location;
        this.pitch = pitch;
    }

    public static PositionedSoundRecord create(ResourceLocation location, float pitch) {
        vigilprobe.Faults.throwAt("sound-throws");
        return new PositionedSoundRecord(location, pitch);
    }

    public static PositionedSoundRecord create(ResourceLocation location) {
        return new PositionedSoundRecord(location, 1.0f);
    }

    public ResourceLocation getSoundLocation() {
        return location;
    }

    public float getPitch() {
        return pitch;
    }
}
