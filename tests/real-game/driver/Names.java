package driver;

import java.lang.reflect.Array;
import java.lang.reflect.Constructor;
import java.lang.reflect.Executable;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.lang.reflect.Modifier;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;

/** The game's classes and members under Mojang's names, whatever the running game calls them: scrambled (the client as shipped, with
 *  Mojang's list of its names), renamed by Fabric (the same list, then Fabric's), or as they are (NeoForge, 26.x). */
final class Names {
    private record Member(String name, String type, String[] params, String now) {}

    /** An argument that is null, with the type that finds the right method. */
    record Null(String type) {}

    private static String list = "";
    private static final Map<String, Integer> blocks = new HashMap<>();
    private static final Map<String, String> shipped = new HashMap<>(), readable = new HashMap<>(), fabric = new HashMap<>();
    private static final Map<String, List<Member>> known = new HashMap<>();
    private static boolean isFabric;
    static ClassLoader loader = Names.class.getClassLoader();

    private Names() {}

    /** kind: vanilla, fabric or mojang. */
    static void read(String kind, String file) throws Exception {
        isFabric = kind.equals("fabric");
        if (kind.equals("mojang")) return;
        list = Files.readString(Path.of(file), StandardCharsets.UTF_8).replace("\r", "");
        for (int at = 0; at < list.length(); ) {
            int end = list.indexOf('\n', at);
            if (end < 0) end = list.length();
            char first = list.charAt(at);
            if (first != ' ' && first != '#') {
                int arrow = list.indexOf(" -> ", at);
                String name = list.substring(at, arrow);
                blocks.put(name, end + 1);
                shipped.put(name, list.substring(arrow + 4, end - 1));
            }
            at = end + 1;
        }
        if (isFabric) {
            String owner = "";
            try (var in = Names.class.getResourceAsStream("/mappings/mappings.tiny")) {
                for (String line : new String(in.readAllBytes(), StandardCharsets.UTF_8).split("\n")) {
                    String[] w = line.strip().split("\t");
                    // The first format of these lists, which has the class in every line, and the second.
                    if (w[0].equals("CLASS")) {
                        fabric.put(w[1].replace('/', '.'), w[2].replace('/', '.'));
                    } else if (w[0].equals("METHOD") || w[0].equals("FIELD")) {
                        fabric.put(w[1].replace('/', '.') + " " + w[3] + " " + w[2], w[4]);
                    } else if (line.startsWith("c\t")) {
                        owner = w[1].replace('/', '.');
                        fabric.put(owner, w[2].replace('/', '.'));
                    } else if (line.startsWith("\tm\t") || line.startsWith("\tf\t")) {
                        fabric.put(owner + " " + w[2] + " " + w[1], w[3]);
                    }
                }
            }
        }
        for (String name : shipped.keySet()) readable.put(now(name), name);
    }

    private static String now(String name) {
        String s = shipped.getOrDefault(name, name);
        return isFabric ? fabric.getOrDefault(s, s) : s;
    }

    static Class<?> type(String name) throws ClassNotFoundException {
        if (name.endsWith("[]")) return Array.newInstance(type(name.substring(0, name.length() - 2)), 0).getClass();
        return switch (name) {
            case "int" -> int.class;
            case "long" -> long.class;
            case "float" -> float.class;
            case "double" -> double.class;
            case "boolean" -> boolean.class;
            case "byte" -> byte.class;
            case "short" -> short.class;
            case "char" -> char.class;
            case "void" -> void.class;
            default -> Class.forName(now(name), true, loader);
        };
    }

    /** The type as the client as shipped writes it in a descriptor, which Fabric's list is ordered by. */
    private static String descriptor(String type) {
        if (type.endsWith("[]")) return "[" + descriptor(type.substring(0, type.length() - 2));
        return switch (type) {
            case "int" -> "I";
            case "long" -> "J";
            case "float" -> "F";
            case "double" -> "D";
            case "boolean" -> "Z";
            case "byte" -> "B";
            case "short" -> "S";
            case "char" -> "C";
            case "void" -> "V";
            default -> "L" + shipped.getOrDefault(type, type).replace('.', '/') + ";";
        };
    }

    /** The members the list gives a class, by its readable name. A field has no params. */
    private static List<Member> members(String name) {
        return known.computeIfAbsent(name, n -> {
            List<Member> all = new ArrayList<>();
            Integer at = blocks.get(n);
            if (at == null) return all;
            for (int i = at; i < list.length() && (list.charAt(i) == ' ' || list.charAt(i) == '#'); ) {
                int end = list.indexOf('\n', i);
                if (end < 0) end = list.length();
                String line = list.substring(i, end).strip();
                i = end + 1;
                if (line.startsWith("#")) continue;
                int arrow = line.lastIndexOf(" -> ");
                String now = line.substring(arrow + 4), left = line.substring(0, arrow);
                left = left.substring(left.lastIndexOf(':', left.indexOf(' ')) + 1);
                String type = left.substring(0, left.indexOf(' ')), rest = left.substring(left.indexOf(' ') + 1);
                int open = rest.indexOf('(');
                String[] params = null;
                if (open >= 0) {
                    String inside = rest.substring(open + 1, rest.indexOf(')'));
                    params = inside.isEmpty() ? new String[0] : inside.split(",");
                    rest = rest.substring(0, open);
                }
                if (isFabric) {
                    StringBuilder d = new StringBuilder();
                    if (params != null) {
                        d.append('(');
                        for (String p : params) d.append(descriptor(p));
                        d.append(')');
                    }
                    d.append(descriptor(type));
                    now = fabric.getOrDefault(shipped.get(n) + " " + now + " " + d, now);
                }
                all.add(new Member(rest, type, params, now));
            }
            return all;
        });
    }

    private static boolean fits(Class<?>[] types, Object[] args) throws ClassNotFoundException {
        if (types.length != args.length) return false;
        for (int i = 0; i < types.length; i++) {
            Object a = args[i];
            if (a instanceof Null n) {
                if (types[i] != type(n.type)) return false;
            } else if (a == null) {
                if (types[i].isPrimitive()) return false;
            } else if (types[i].isPrimitive()) {
                if (Array.get(Array.newInstance(types[i], 1), 0).getClass() != a.getClass()) return false;
            } else if (!types[i].isInstance(a)) {
                return false;
            }
        }
        return true;
    }

    private static Object[] plain(Object[] args) {
        return Arrays.stream(args).map(a -> a instanceof Null ? null : a).toArray();
    }

    /** The class, those above it, then everything they implement. */
    private static Set<Class<?>> line(Class<?> c) {
        Set<Class<?>> all = new LinkedHashSet<>();
        for (Class<?> k = c; k != null; k = k.getSuperclass()) all.add(k);
        for (Class<?> k : List.copyOf(all)) addInterfaces(k, all);
        return all;
    }

    private static void addInterfaces(Class<?> c, Set<Class<?>> all) {
        for (Class<?> i : c.getInterfaces()) if (all.add(i)) addInterfaces(i, all);
    }

    private static Object invoke(Object on, Class<?> c, String name, Object[] args) throws Exception {
        for (Class<?> k : line(c)) {
            for (Member m : members(readable.getOrDefault(k.getName(), k.getName()))) {
                if (m.params == null || m.params.length != args.length || !m.name.equals(name)) continue;
                Class<?>[] types = new Class<?>[args.length];
                for (int i = 0; i < types.length; i++) types[i] = type(m.params[i]);
                if (!fits(types, args)) continue;
                Method found;
                try {
                    found = k.getDeclaredMethod(m.now, types);
                } catch (NoSuchMethodException e) {
                    continue;
                }
                if (on == null && !Modifier.isStatic(found.getModifiers())) continue;
                found.setAccessible(true);
                return found.invoke(on, plain(args));
            }
            for (Method m : k.getDeclaredMethods()) {
                if (!m.getName().equals(name) || m.isBridge() || !fits(m.getParameterTypes(), args)) continue;
                if (on == null && !Modifier.isStatic(m.getModifiers())) continue;
                m.setAccessible(true);
                return m.invoke(on, plain(args));
            }
        }
        throw new NoSuchMethodException(readable.getOrDefault(c.getName(), c.getName()) + "." + name + Arrays.toString(args));
    }

    static Object call(Object on, String name, Object... args) throws Exception {
        return invoke(on, on.getClass(), name, args);
    }

    /** A static method. */
    static Object in(String type, String name, Object... args) throws Exception {
        return invoke(null, type(type), name, args);
    }

    static Object make(String type, Object... args) throws Exception {
        for (Constructor<?> c : type(type).getDeclaredConstructors()) {
            if (!fits(((Executable) c).getParameterTypes(), args)) continue;
            c.setAccessible(true);
            return c.newInstance(plain(args));
        }
        throw new NoSuchMethodException("new " + type + Arrays.toString(args));
    }

    private static Field field(Class<?> c, String name) throws NoSuchFieldException {
        for (Class<?> k : line(c)) {
            String now = name;
            for (Member m : members(readable.getOrDefault(k.getName(), k.getName()))) {
                if (m.params == null && m.name.equals(name)) now = m.now;
            }
            try {
                Field f = k.getDeclaredField(now);
                f.setAccessible(true);
                return f;
            } catch (NoSuchFieldException e) {
                // The next class up may have it.
            }
        }
        throw new NoSuchFieldException(readable.getOrDefault(c.getName(), c.getName()) + "." + name);
    }

    static Object get(Object on, String name) throws Exception {
        return field(on.getClass(), name).get(on);
    }

    static void set(Object on, String name, Object value) throws Exception {
        field(on.getClass(), name).set(on, value);
    }

    static boolean has(Object on, String name) {
        try {
            return field(on.getClass(), name) != null;
        } catch (NoSuchFieldException e) {
            return false;
        }
    }

    static boolean exists(String type) {
        try {
            return type(type) != null;
        } catch (ClassNotFoundException e) {
            return false;
        }
    }

    /** A static field. */
    static Object of(String type, String name) throws Exception {
        return field(type(type), name).get(null);
    }

    static double number(Object on, String method) throws Exception {
        return ((Number) call(on, method)).doubleValue();
    }

    /** The class's readable name without its package. */
    static String shortName(Object o) {
        if (o == null) return "none";
        String name = readable.getOrDefault(o.getClass().getName(), o.getClass().getName());
        return name.substring(name.lastIndexOf('.') + 1);
    }
}
