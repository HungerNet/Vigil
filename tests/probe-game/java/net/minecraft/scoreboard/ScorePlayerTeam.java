// Stand-in (P9_PLAN.md §4.4): MCP names and signatures of the members Vigil binds.
package net.minecraft.scoreboard;

import net.minecraft.util.EnumChatFormatting;
import vigilprobe.Probe;

public class ScorePlayerTeam extends Team {
    private final String name;
    private String prefix = "", suffix = "";
    private EnumChatFormatting chatFormat = EnumChatFormatting.RESET;

    public ScorePlayerTeam(String name, String prefix, String suffix, EnumChatFormatting format) {
        this.name = name;
        this.prefix = prefix;
        this.suffix = suffix;
        this.chatFormat = format;
    }

    public String getRegisteredName() {
        return name;
    }

    public String getPrefix() {
        return prefix;
    }

    public String getSuffix() {
        return suffix;
    }

    public void setSuffix(String suffix) {
        Probe.event("team " + name + " suffix " + suffix);
        this.suffix = suffix;
    }

    public EnumChatFormatting getChatFormat() {
        return chatFormat;
    }

    public static String formatPlayerName(Team team, String name) {
        if (!(team instanceof ScorePlayerTeam)) return name;
        ScorePlayerTeam t = (ScorePlayerTeam) team;
        return t.prefix + name + t.suffix;
    }
}
