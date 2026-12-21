// Stand-in (P9_PLAN.md §4.4): MCP names and signatures of the members Vigil binds.
package com.mojang.authlib.properties;

import java.util.ArrayList;
import java.util.Collection;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

public class PropertyMap {
    private final Map<String, List<Property>> map = new LinkedHashMap<String, List<Property>>();

    public Collection<Property> get(Object key) {
        List<Property> l = map.get(key);
        return l == null ? new ArrayList<Property>() : l;
    }

    public void put(String key, Property p) {
        List<Property> l = map.get(key);
        if (l == null) map.put(key, l = new ArrayList<Property>());
        l.add(p);
    }
}
