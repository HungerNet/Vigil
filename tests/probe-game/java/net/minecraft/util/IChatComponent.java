// Stand-in (P9_PLAN.md §4.4): MCP names and signatures of the members Vigil binds.
package net.minecraft.util;

public interface IChatComponent {
    String getFormattedText();

    String getUnformattedText();

    class Serializer {
        /** The probe's chat JSON is {"text":"..."}; anything else becomes its raw text. */
        public static IChatComponent jsonToComponent(String json) {
            String t = json;
            int k = json.indexOf("\"text\":\"");
            if (k >= 0) {
                int s = k + 8, e = json.indexOf('"', s);
                if (e > s) t = json.substring(s, e);
            }
            return new ChatComponentText(t);
        }
    }
}
