// Stand-in: MCP names and signatures of the members Vigil binds.
package net.minecraft.scoreboard;

public class Score {
    private final String playerName;
    public final int points;

    public Score(String playerName, int points) {
        this.playerName = playerName;
        this.points = points;
    }

    public String getPlayerName() {
        return playerName;
    }
}
