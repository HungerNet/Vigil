// Stand-in (P9_PLAN.md §4.4): MCP names and signatures of the members Vigil binds.
package com.mojang.authlib.properties;

public class Property {
    private final String name, value;

    public Property(String name, String value) {
        this.name = name;
        this.value = value;
    }

    public String getName() {
        return name;
    }

    public String getValue() {
        return value;
    }
}
