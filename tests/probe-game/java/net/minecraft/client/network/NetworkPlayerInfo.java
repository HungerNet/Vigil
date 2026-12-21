// Stand-in (P9_PLAN.md §4.4): MCP names and signatures of the members Vigil binds.
package net.minecraft.client.network;

import com.mojang.authlib.GameProfile;
import net.minecraft.scoreboard.ScorePlayerTeam;

public class NetworkPlayerInfo {
    private final GameProfile profile;
    public int responseTime;
    public ScorePlayerTeam team;

    public NetworkPlayerInfo(GameProfile profile, int responseTime) {
        this.profile = profile;
        this.responseTime = responseTime;
    }

    public GameProfile getGameProfile() {
        return profile;
    }

    public int getResponseTime() {
        return responseTime;
    }

    public ScorePlayerTeam getPlayerTeam() {
        return team;
    }
}
