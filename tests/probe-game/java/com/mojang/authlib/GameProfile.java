// Stand-in (P9_PLAN.md §4.4): MCP names and signatures of the members Vigil binds.
package com.mojang.authlib;

import com.mojang.authlib.properties.PropertyMap;
import java.util.UUID;

public class GameProfile {
    private final UUID id;
    private final String name;
    private final PropertyMap properties = new PropertyMap();

    public GameProfile(UUID id, String name) {
        this.id = id;
        this.name = name;
    }

    public UUID getId() {
        return id;
    }

    public String getName() {
        return name;
    }

    public PropertyMap getProperties() {
        return properties;
    }
}
