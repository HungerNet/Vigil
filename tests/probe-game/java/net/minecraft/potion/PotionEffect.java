// Stand-in (P9_PLAN.md §4.4): MCP names and signatures of the members Vigil binds.
package net.minecraft.potion;

public class PotionEffect {
    private final int id, amplifier;

    public PotionEffect(int id, int amplifier) {
        this.id = id;
        this.amplifier = amplifier;
    }

    public int getPotionID() {
        return id;
    }

    public int getAmplifier() {
        return amplifier;
    }
}
