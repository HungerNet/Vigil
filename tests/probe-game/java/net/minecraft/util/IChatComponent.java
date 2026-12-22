// Stand-in (P9_PLAN.md §4.4): MCP names and signatures of the members Vigil binds.
package net.minecraft.util;

public interface IChatComponent {
    String getFormattedText();

    String getUnformattedText();

    class Serializer {
        /** The texts of {"text":..,"extra":[..]} joined, and what a click does. */
        public static IChatComponent jsonToComponent(String json) {
            vigilprobe.Faults.throwAt("json-throws");
            vigilprobe.Json root = vigilprobe.Json.parse(json);
            StringBuilder text = new StringBuilder(root.string("text"));
            for (vigilprobe.Json extra : root.list("extra")) text.append(extra.string("text"));
            vigilprobe.Json click = root.get("clickEvent");
            return new ChatComponentText(text.toString(),
                                         click == null ? null : click.string("action") + " " + click.string("value"));
        }
    }
}
