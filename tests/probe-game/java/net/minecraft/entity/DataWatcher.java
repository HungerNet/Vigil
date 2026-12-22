// Stand-in (P9_PLAN.md §4.4): MCP names and signatures of the members Vigil binds.
package net.minecraft.entity;

import java.util.HashMap;
import java.util.Map;

public class DataWatcher {
    private final Map<Integer, Integer> ints = new HashMap<Integer, Integer>();

    public int getWatchableObjectInt(int id) {
        Integer v = ints.get(id);
        return v == null ? 0 : v;
    }

    public void updateObject(int id, int value) {
        ints.put(id, value);
    }
}
