package old; // (The game's own scrambled classes have none, and are signed.)

import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.lang.reflect.Modifier;
import java.util.ArrayList;
import java.util.List;

/**
 * Prints film/1.8.9.txt: what each block of 1.8.9 sounds like to step on and to place, by its number. Asks Mojang's client, whose names are scrambled:
 * kb is Bootstrap, afh Block, afh$b its SoundType.
 *
 * javac -d OUT OldSounds.java, then java -cp OUT;1.8.9.jar;LIBRARIES old.OldSounds. The libraries are those that the version's file lists.
 */
public class OldSounds {
    public static void main(String[] args) throws Exception {
        var out = System.out; // (the game puts its log before what is written later)
        Class.forName("kb").getMethod("c").invoke(null);
        Class<?> block = Class.forName("afh"), type = Class.forName("afh$b");
        Method byId = null;
        for (Method m : block.getDeclaredMethods()) {
            Class<?>[] asks = m.getParameterTypes();
            if (Modifier.isStatic(m.getModifiers()) && m.getReturnType() == block && asks.length == 1 && asks[0] == int.class) {
                byId = m;
            }
        }
        Field sound = null;
        for (Field f : block.getDeclaredFields()) {
            if (!Modifier.isStatic(f.getModifiers()) && f.getType() == type) {
                sound = f;
            }
        }
        sound.setAccessible(true);
        List<String> kinds = new ArrayList<>(), ranges = new ArrayList<>();
        int first = 1, of = -1;
        for (int id = 1; id <= 256; id++) {
            Object b = id == 256 ? null : byId.invoke(null, id);
            int kind = -1;
            // (Water, lava and fire: what the game has for them nobody hears.)
            if (b != null && !(id >= 8 && id <= 11) && id != 51 && sound.get(b) != null) {
                Object s = sound.get(b);
                String text = type.getMethod("c").invoke(s) + " " + type.getMethod("b").invoke(s) + " " + type.getMethod("d").invoke(s) + " "
                        + type.getMethod("e").invoke(s);
                kind = kinds.indexOf(text);
                if (kind < 0) {
                    kind = kinds.size();
                    kinds.add(text);
                }
            }
            if (kind != of) {
                if (of >= 0) {
                    ranges.add("sounds " + first + " " + (id - 1) + " " + of);
                }
                first = id;
                of = kind;
            }
        }
        out.println("# Minecraft 1.8.9: what its blocks sound like, by their numbers. Made by tools/replay/OldSounds.java.");
        kinds.forEach(k -> out.println("noise " + k));
        ranges.forEach(out::println);
    }
}
