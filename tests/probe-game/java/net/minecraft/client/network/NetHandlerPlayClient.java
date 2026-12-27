// Stand-in: MCP names and signatures of the members Vigil binds.
package net.minecraft.client.network;

import java.util.LinkedHashMap;
import java.util.Map;
import java.util.UUID;

public class NetHandlerPlayClient {
    public final Map<UUID, NetworkPlayerInfo> playerInfo = new LinkedHashMap<UUID, NetworkPlayerInfo>();

    public NetworkPlayerInfo getPlayerInfo(UUID id) {
        return playerInfo.get(id);
    }
}
