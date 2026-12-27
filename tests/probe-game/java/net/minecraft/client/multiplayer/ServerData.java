// Stand-in: MCP names and signatures of the members Vigil binds.
package net.minecraft.client.multiplayer;

public class ServerData {
    public String serverName;
    public String serverIP;

    public ServerData(String name, String ip) {
        serverName = name;
        serverIP = ip;
    }
}
