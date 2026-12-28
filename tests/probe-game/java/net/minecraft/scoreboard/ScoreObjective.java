// Stand-in: MCP names and signatures of the members Vigil binds.
package net.minecraft.scoreboard;

public class ScoreObjective {
    private final String displayName;

    public ScoreObjective(String displayName) {
        this.displayName = displayName;
    }

    public String getDisplayName() {
        return displayName;
    }
}
