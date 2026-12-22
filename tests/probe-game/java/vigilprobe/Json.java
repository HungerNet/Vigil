// The probe's JSON reader, for the chat JSON Vigil hands to IChatComponent$Serializer.
package vigilprobe;

import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

public final class Json {
    private final Object value;

    private Json(Object value) {
        this.value = value;
    }

    /** The document, or an IllegalArgumentException where the game would refuse it. */
    public static Json parse(String text) {
        Reader r = new Reader(text);
        Json v = r.value();
        r.space();
        if (r.at != text.length()) throw r.bad("text after the document");
        return v;
    }

    @SuppressWarnings("unchecked")
    public Json get(String key) {
        return value instanceof Map ? ((Map<String, Json>) value).get(key) : null;
    }

    /** The member's text, or "". */
    public String string(String key) {
        Json v = get(key);
        return v == null || !(v.value instanceof String) ? "" : (String) v.value;
    }

    /** The member's elements, or none. */
    @SuppressWarnings("unchecked")
    public List<Json> list(String key) {
        Json v = get(key);
        return v == null || !(v.value instanceof List) ? new ArrayList<Json>() : (List<Json>) v.value;
    }

    private static final class Reader {
        final String s;
        int at;

        Reader(String s) {
            this.s = s;
        }

        IllegalArgumentException bad(String why) {
            return new IllegalArgumentException("chat JSON: " + why + " at " + at + ": " + s);
        }

        void space() {
            while (at < s.length() && Character.isWhitespace(s.charAt(at))) ++at;
        }

        char next() {
            space();
            if (at >= s.length()) throw bad("it ends early");
            return s.charAt(at);
        }

        void expect(char c) {
            if (next() != c) throw bad("expected " + c);
            ++at;
        }

        Json value() {
            char c = next();
            if (c == '{') {
                Map<String, Json> m = new LinkedHashMap<String, Json>();
                ++at;
                while (next() != '}') {
                    if (!m.isEmpty()) expect(',');
                    next();
                    String key = string();
                    expect(':');
                    m.put(key, value());
                }
                ++at;
                return new Json(m);
            }
            if (c == '[') {
                List<Json> l = new ArrayList<Json>();
                ++at;
                while (next() != ']') {
                    if (!l.isEmpty()) expect(',');
                    l.add(value());
                }
                ++at;
                return new Json(l);
            }
            if (c == '"') return new Json(string());
            int start = at;
            while (at < s.length() && ",]} \t\r\n".indexOf(s.charAt(at)) < 0) ++at;
            String word = s.substring(start, at);
            if (word.equals("true") || word.equals("false")) return new Json(Boolean.valueOf(word));
            if (word.equals("null")) return new Json(null);
            return new Json(Double.valueOf(word));
        }

        String string() {
            if (s.charAt(at) != '"') throw bad("expected a string");
            StringBuilder b = new StringBuilder();
            while (true) {
                if (++at >= s.length()) throw bad("an open string");
                char c = s.charAt(at);
                if (c == '"') {
                    ++at;
                    return b.toString();
                }
                if (c != '\\') {
                    b.append(c);
                    continue;
                }
                char e = s.charAt(++at);
                if (e == 'u') {
                    b.append((char) Integer.parseInt(s.substring(at + 1, at + 5), 16));
                    at += 4;
                } else {
                    int k = "nrtbf".indexOf(e);
                    b.append(k < 0 ? e : "\n\r\t\b\f".charAt(k));
                }
            }
        }
    }
}
