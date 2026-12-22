// The probe's scripted world (P9_PLAN.md §4.4): a synthetic server with players, teams, a sidebar,
// a tab list, chat and a shop. Every name and value is made up and deterministic.
package vigilprobe;

import com.mojang.authlib.GameProfile;
import com.mojang.authlib.properties.Property;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Base64;
import java.util.List;
import java.util.UUID;
import net.minecraft.client.Minecraft;
import net.minecraft.client.entity.AbstractClientPlayer;
import net.minecraft.client.entity.EntityOtherPlayerMP;
import net.minecraft.client.entity.EntityPlayerSP;
import net.minecraft.client.multiplayer.ServerData;
import net.minecraft.client.multiplayer.WorldClient;
import net.minecraft.client.network.NetHandlerPlayClient;
import net.minecraft.client.network.NetworkPlayerInfo;
import net.minecraft.item.Item;
import net.minecraft.item.ItemStack;
import net.minecraft.potion.PotionEffect;
import net.minecraft.scoreboard.Score;
import net.minecraft.scoreboard.ScoreObjective;
import net.minecraft.scoreboard.ScorePlayerTeam;
import net.minecraft.scoreboard.Scoreboard;
import net.minecraft.util.EnumChatFormatting;

final class Worlds {
    static final String HOST = "mc.hypixel.net";

    final Minecraft mc;
    final WorldClient world = new WorldClient();
    final NetHandlerPlayClient net = new NetHandlerPlayClient();
    final List<AbstractClientPlayer> others = new ArrayList<AbstractClientPlayer>();
    EntityPlayerSP self;
    /** The circle the others walk: 6 blocks is 0.3 a tick; 5 is a sprint's 0.25. */
    double radius = 6.0;

    Worlds(Minecraft mc) {
        this.mc = mc;
    }

    static UUID uuid(String name) {
        return UUID.nameUUIDFromBytes(("probe:" + name).getBytes(StandardCharsets.UTF_8));
    }

    static GameProfile profile(String name) {
        GameProfile p = new GameProfile(uuid(name), name);
        p.getProperties().put("textures", new Property("textures", "e30="));
        return p;
    }

    ScorePlayerTeam team(String id, String color, EnumChatFormatting format) {
        ScorePlayerTeam t = new ScorePlayerTeam(id, color, "", format);
        return t;
    }

    void addInfo(AbstractClientPlayer p, ScorePlayerTeam team, int ping) {
        NetworkPlayerInfo info = new NetworkPlayerInfo(p.getGameProfile(), ping);
        info.team = team;
        net.playerInfo.put(p.getGameProfile().getId(), info);
        p.team = team;
        world.getScoreboard().playerTeams.put(p.getName(), team);
    }

    /** Hypixel's nicked players have version 1 ids; this one wears a skin another account owns. */
    static GameProfile nickedProfile(String name) {
        UUID u = uuid(name);
        GameProfile p = new GameProfile(new UUID((u.getMostSignificantBits() & ~0xF000L) | 0x1000L, u.getLeastSignificantBits()), name);
        String textures = "{\"profileId\":\"" + uuid("ProbeOwner").toString().replace("-", "") + "\",\"profileName\":\"ProbeOwner\","
                + "\"textures\":{\"SKIN\":{\"url\":\"http://textures.minecraft.net/texture/0123456789abcdef\"}}}";
        p.getProperties().put("textures", new Property("textures", Base64.getEncoder().encodeToString(textures.getBytes(StandardCharsets.UTF_8))));
        return p;
    }

    /** The local player, on team (null: none). */
    Worlds self(ScorePlayerTeam team) {
        radius = 5.0;
        self = new EntityPlayerSP(world, profile("ProbeSelf"));
        self.moveTo(0.5, 64.0, 0.5, 0.0f, 0.0f);
        world.spawn(self);
        addInfo(self, team, 25);
        return this;
    }

    /** Another player, with entity id id (0: the next one), team (null: none) and ping (-1: not in the tab list). */
    AbstractClientPlayer add(GameProfile profile, int id, ScorePlayerTeam team, int ping) {
        EntityOtherPlayerMP o = new EntityOtherPlayerMP(world, profile);
        if (id > 0) o.entityId = id;
        o.moveTo(5.0, 64.0, 0.0, 0.0f, 0.0f);
        world.spawn(o);
        if (ping >= 0) addInfo(o, team, ping);
        others.add(o);
        return o;
    }

    Worlds floor(int radius) {
        for (int x = -radius; x <= radius; ++x)
            for (int z = -radius; z <= radius; ++z) world.blocks.put(WorldClient.key(x, 63, z), 35);
        return this;
    }

    /** The sidebar's title and lines, top first (title null: no sidebar). */
    Worlds sidebar(String title, String... lines) {
        Scoreboard sb = world.getScoreboard();
        sb.sidebar = title == null ? null : new ScoreObjective(title);
        sb.sidebarScores.clear();
        for (int i = 0; i < lines.length; ++i) sb.sidebarScores.add(new Score(lines[i], lines.length - i));
        return this;
    }

    /** The game enters this world, on the server at host (null: single player). */
    Worlds enter(String host) {
        mc.join(host == null ? null : new ServerData("Probe", host), world, self, net);
        return this;
    }

    /** The local player respawns: a new entity in the same world. */
    void respawn() {
        world.remove(self);
        EntityPlayerSP again = new EntityPlayerSP(world, self.getGameProfile());
        again.moveTo(0.5, 64.0, 0.5, 0.0f, 0.0f);
        again.team = self.team;
        world.spawn(again);
        self = again;
        mc.thePlayer = again;
    }

    /** A Bed Wars game: the local player on red, three others on blue, green and yellow. */
    Worlds joinBedWars() {
        ScorePlayerTeam red = team("Red", "\u00a7c\u00a7lR \u00a7c", EnumChatFormatting.RED);
        ScorePlayerTeam blue = team("Blue", "\u00a79\u00a7lB \u00a79", EnumChatFormatting.BLUE);
        ScorePlayerTeam green = team("Green", "\u00a7a\u00a7lG \u00a7a", EnumChatFormatting.GREEN);
        ScorePlayerTeam yellow = team("Yellow", "\u00a7e\u00a7lY \u00a7e", EnumChatFormatting.YELLOW);
        self = new EntityPlayerSP(world, profile("ProbeSelf"));
        self.moveTo(0.5, 64.0, 0.5, 0.0f, 0.0f);
        world.spawn(self);
        addInfo(self, red, 25);
        String[] names = {"ProbeBlue", "ProbeGreen", "ProbeYellow"};
        ScorePlayerTeam[] teams = {blue, green, yellow};
        for (int i = 0; i < names.length; ++i) {
            EntityOtherPlayerMP o = new EntityOtherPlayerMP(world, profile(names[i]));
            o.moveTo(4.0 + 3.0 * i, 64.0, 6.0, 180.0f, 0.0f);
            o.heldItem = new ItemStack(new Item(267), "Iron Sword");
            world.spawn(o);
            addInfo(o, teams[i], 40 + 30 * i);
            others.add(o);
        }
        for (int x = -8; x <= 8; ++x)
            for (int z = -8; z <= 8; ++z) world.blocks.put(WorldClient.key(x, 63, z), 35);
        Scoreboard sb = world.getScoreboard();
        sb.sidebar = new ScoreObjective("\u00a7e\u00a7lBED WARS");
        String[] lines = {"\u00a77Mode: Solo", " ", "\u00a7cR \u00a7fRed: \u00a7a\u2714", "\u00a79B \u00a7fBlue: \u00a7a\u2714",
                          "\u00a7aG \u00a7fGreen: \u00a7a\u2714", "\u00a7eY \u00a7fYellow: \u00a7a\u2714", "  ", "\u00a7ewww.hypixel.net"};
        for (int i = 0; i < lines.length; ++i) sb.sidebarScores.add(new Score(lines[i], lines.length - i));
        mc.join(new ServerData("Hypixel", HOST), world, self, net);
        return this;
    }

    /** One tick of movement: the others circle the local player; one sprints, one blocks. */
    void tick(int tick) {
        self.moveTo(self.posX, self.posY, self.posZ + 0.01, self.rotationYaw + 1.0f, 0.0f);
        self.rotationYawHead = self.rotationYaw;
        for (int i = 0; i < others.size(); ++i) {
            AbstractClientPlayer o = others.get(i);
            double a = (tick + 40 * i) / 20.0;
            o.moveTo(radius * Math.cos(a), 64.0, radius * Math.sin(a), (float) Math.toDegrees(a), 5.0f);
            o.rotationYawHead = o.rotationYaw;
            o.sprinting = i == 0 && tick % 40 < 20;
            o.blocking = i == 1 && tick % 30 < 10;
            o.isSwingInProgress = i == 2 && tick % 10 < 3;
            o.swingProgressInt = o.isSwingInProgress ? tick % 10 : 0;
        }
    }

    void potion(int index, int id, int amplifier) {
        others.get(index).potions.add(new PotionEffect(id, amplifier));
    }

    void hurt(int index, float health) {
        AbstractClientPlayer o = others.get(index);
        o.health = health;
        o.hurtTime = 10;
    }

    void leave(int index) {
        AbstractClientPlayer o = others.remove(index);
        world.remove(o);
        net.playerInfo.remove(o.getGameProfile().getId());
    }

    void chat(String text) {
        mc.ingameGUI.getChatGUI().receive(text);
    }
}
