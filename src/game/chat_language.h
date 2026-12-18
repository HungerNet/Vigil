#pragma once
// Vigil — the suspicion language of the surfaces the runtime writes itself: the chat lines (detection
// alerts, the match briefing, the activation and hotkey notices) and the world highlight's tiers.
//
// The interface draws the same language (vigil-app's suspicion.rs); these were the C++ interface's
// (src/ui/suspicion.*) and moved here unchanged when it was removed (RUST_PLAN.md P7C-1,
// P7C_COMPLETION_PLAN.md §3.2). Since the P7D switch they read the Rust engine's query answers
// (shadow/engine_queries.h), and the runtime's decisions on them are pure functions here (library
// vigil_runtime, no JNI), so the offline harness runs the runtime's real code (VigilShadow --runtime).
// Key names (the activation and hotkey notices) are core/key_names.h, shared with the launcher.

#include "../shadow/engine_queries.h"
#include "highlight.h"

#include <functional>
#include <string>
#include <vector>

namespace vigil::game {

using shadow::RuntimeAlert;
using shadow::RuntimePlayer;
using shadow::RuntimeState;

enum class Tier { Clear, Low, Elevated, High, Critical };

Tier tierOf(float confidence);          // 15 / 40 / 65 / 85
// Shapes for surfaces Vigil cannot draw on (chat). Distinct shapes, so they read without color.
const char* tierGlyph(Tier t);          // none below Elevated; ◇ Elevated, ◆ High, ⚠ Critical
inline constexpr const char* kGlyphWatching = "\xE2\x97\x8E";   // ◎
inline constexpr const char* kGlyphConfirmed = "\xE2\x9C\x96";  // ✖
inline constexpr const char* kGlyphNicked = "\xE2\x89\x88";     // ≈

struct PlayerMarks {
    bool watched = false;
    bool confirmed = false;
    bool exempt = false;
    bool nicked = false;
};

// What the identity tools know of a player (the runtime asks identity::Service; offline: nothing).
struct NickInfo {
    bool nicked = false;
    std::string realName;
    std::vector<std::string> candidates;
};
using NickLookup = std::function<bool(const std::string& key, NickInfo& out)>;

// ── Match briefing ───────────────────────────────────────────────────────────────────────────
struct BriefingEntry {
    std::string key, name;
    float suspicion = 0.f;
    PlayerMarks marks;
    std::string reason;          // why they are listed ("Confirmed by you · KillAura")
    int priority = 0;            // lower first
};
struct Briefing {
    int players = 0;             // players in this game
    std::vector<BriefingEntry> entries;
};
// Who in the current game is worth knowing about: confirmed, watched, detected in earlier
// sessions, carried high suspicion from an earlier game, nicked.
Briefing buildBriefing(const std::vector<RuntimePlayer>& players, const NickLookup& nicks);
// The briefing's chat line (at most four players, then "+N"); "" when there is no one to name.
std::string briefingLine(const Briefing& b);
// When the chat briefing is due: three seconds into each match, once (Runtime::announceMatch).
struct BriefingClock {
    std::uint64_t briefedMatch = 0;   // the last match the clock was set for
    double dueMs = -1.0;
    // True once per match, at the first state at least three seconds in, if the match is still on.
    bool due(const RuntimeState& s);
};

// ── The world highlight ──────────────────────────────────────────────────────────────────────
struct HighlightSettings {
    float threshold = 50.f;
    bool fill = true;
    bool confirmedToo = true;
    bool markers = true;
};
// The theme's colors for a confidence: the severity color and the verdict color (0xRRGGBB).
using HighlightColors = std::function<void(float confidence, int& severityRgb, int& verdictRgb)>;
// Whether entity `entityId` is highlighted, and how: the first present, non-local player with that
// entity id; exempt players never; below the threshold only when confirmed (and confirmedToo).
bool highlightStyle(const std::vector<RuntimePlayer>& players, int entityId, const HighlightSettings& s,
                    const HighlightColors& colors, HighlightStyle& out);
// The first present, non-local player who needs the world hook (at or above the threshold, or confirmed
// with confirmedToo); null when none.
const RuntimePlayer* highlightTrigger(const std::vector<RuntimePlayer>& players, float threshold, bool confirmedToo);

// ── /vigil <player> ──────────────────────────────────────────────────────────────────────────
// The key of the first session player whose name, lower-cased (ASCII), is `lowerName`; "" when none.
std::string resolvePlayer(const std::vector<RuntimePlayer>& players, const std::string& lowerName);

}  // namespace vigil::game
