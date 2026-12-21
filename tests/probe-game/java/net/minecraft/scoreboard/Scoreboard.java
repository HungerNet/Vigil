// Stand-in (P9_PLAN.md §4.4): MCP names and signatures of the members Vigil binds.
package net.minecraft.scoreboard;

import java.util.ArrayList;
import java.util.Collection;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

public class Scoreboard {
    public ScoreObjective sidebar;
    public final List<Score> sidebarScores = new ArrayList<Score>();
    public final Map<String, ScorePlayerTeam> playerTeams = new HashMap<String, ScorePlayerTeam>();

    public ScoreObjective getObjectiveInDisplaySlot(int slot) {
        return slot == 1 ? sidebar : null;
    }

    public Collection<Score> getSortedScores(ScoreObjective objective) {
        return objective == sidebar ? new ArrayList<Score>(sidebarScores) : new ArrayList<Score>();
    }

    public ScorePlayerTeam getPlayersTeam(String name) {
        return playerTeams.get(name);
    }
}
