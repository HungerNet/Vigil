#pragma once
// Vigil game layer — chat presentation of detections and match briefings.
//
// Chat lines use the suspicion language's shapes (src/game/chat_language.h) next to names, so they read
// without color — under rank colors, chat mods and color-blindness: ◇ elevated, ◆ high, ⚠ critical,
// ✖ confirmed by you, ◎ watching, ≈ nicked. Colors only reinforce. Since the P7D switch an alert is the
// Rust engine's query answer (shadow/engine_queries.h); library vigil_runtime (no JNI).

#include "../shadow/engine_queries.h"

#include <string>

namespace vigil::game {

struct ChatMarks {
    std::string glyph;        // tier glyph ("" below Elevated)
    bool confirmed = false;   // the user's verdict
    bool watched = false;
};

// The shapes an alert's line carries: its tier's glyph and the player's marks now.
ChatMarks alertMarks(const shadow::RuntimeAlert& alert);

// Builds the Minecraft JSON chat component for a detection alert:
//   [Vigil] ◆ Name · KillAura 82%
// Hovering shows the evidence that produced the detection; clicking optionally runs /wdr.
std::string buildAlertJson(const shadow::RuntimeAlert& alert, bool clickToReport, const ChatMarks& marks);

// Plain legacy-formatted line (fallback when JSON components are unavailable).
std::string buildAlertLegacy(const shadow::RuntimeAlert& alert, const ChatMarks& marks);

// Prefix for Vigil-originated chat lines.
std::string chatPrefix();

}  // namespace vigil::game
