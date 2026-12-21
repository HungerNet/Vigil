// Stand-in (P9_PLAN.md §4.4): MCP names and signatures of the members Vigil binds.
package net.minecraft.util;

public enum EnumChatFormatting {
    BLACK(0), DARK_BLUE(1), DARK_GREEN(2), DARK_AQUA(3), DARK_RED(4), DARK_PURPLE(5), GOLD(6), GRAY(7),
    DARK_GRAY(8), BLUE(9), GREEN(10), AQUA(11), RED(12), LIGHT_PURPLE(13), YELLOW(14), WHITE(15), RESET(-1);

    private final int colorIndex;

    EnumChatFormatting(int colorIndex) {
        this.colorIndex = colorIndex;
    }

    public int getColorIndex() {
        return colorIndex;
    }
}
