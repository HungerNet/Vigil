#include "chat_language.h"

#include "alerts.h"

#include <algorithm>

namespace vigil::game {

namespace {

// minecraft_util.cpp's LowerAscii (that file needs JNI; this library does not).
std::string lowerAscii(std::string s) {
    for (char& c : s) {
        if (c >= 'A' && c <= 'Z') c = static_cast<char>(c - 'A' + 'a');
    }
    return s;
}

}  // namespace

Tier tierOf(float c) {
    if (c < 15.f) return Tier::Clear;
    if (c < 40.f) return Tier::Low;
    if (c < 65.f) return Tier::Elevated;
    if (c < 85.f) return Tier::High;
    return Tier::Critical;
}

const char* tierGlyph(Tier t) {
    switch (t) {
        case Tier::Elevated: return "\xE2\x97\x87";   // ◇
        case Tier::High: return "\xE2\x97\x86";       // ◆
        case Tier::Critical: return "\xE2\x9A\xA0";   // ⚠
        default: return "";
    }
}

Briefing buildBriefing(const std::vector<RuntimePlayer>& players, const NickLookup& nicks) {
    Briefing b;
    for (const RuntimePlayer& r : players) {
        if (r.local || !r.inThisGame || !r.participant) continue;
        ++b.players;
        BriefingEntry be;
        be.key = r.key;
        be.name = r.name;
        be.suspicion = r.suspicion;
        be.marks.watched = r.watched;
        be.marks.confirmed = r.confirmed;
        be.marks.exempt = r.exempt;
        NickInfo nick;
        be.marks.nicked = nicks && nicks(r.key, nick) && nick.nicked;
        if (be.marks.exempt) continue;   // the user decided this player isn't worth judging
        if (be.marks.confirmed) {
            be.priority = 0;
            be.reason = "Confirmed by you";
            if (!r.firstReason.empty()) be.reason += " \xC2\xB7 " + r.firstReason;
        } else if (be.marks.watched) {
            be.priority = 1;
            be.reason = "On your watchlist";
        } else if (r.priorDetections > 0) {
            be.priority = 2;
            be.reason = "Detected " + std::to_string(r.priorDetections) + (r.priorDetections == 1 ? " time" : " times") +
                        " in earlier sessions";
        } else if (r.peakSuspicion >= 65.f && r.scenesSeen > 1) {
            be.priority = 3;
            be.reason = "High suspicion in an earlier game";
        } else if (be.marks.nicked) {
            be.priority = 4;
            be.reason = !nick.realName.empty() ? "Nicked \xC2\xB7 likely " + nick.realName
                      : nick.candidates.size() == 1 ? "Nicked \xC2\xB7 likely " + nick.candidates.front() : "Nicked";
        } else {
            continue;
        }
        b.entries.push_back(be);
    }
    std::stable_sort(b.entries.begin(), b.entries.end(), [](const BriefingEntry& a, const BriefingEntry& c) {
        if (a.priority != c.priority) return a.priority < c.priority;
        return a.suspicion > c.suspicion;
    });
    return b;
}

std::string briefingLine(const Briefing& b) {
    if (b.entries.empty()) return {};
    std::string line = chatPrefix() + "\xC2\xA7" "7Match briefing \xC2\xB7 " + std::to_string(b.players) + " players:";
    const std::size_t shown = std::min<std::size_t>(4, b.entries.size());
    for (std::size_t i = 0; i < shown; ++i) {
        const BriefingEntry& e = b.entries[i];
        const std::string shape = e.marks.confirmed ? "\xC2\xA7" "d" + std::string(kGlyphConfirmed)
                                : e.marks.watched ? "\xC2\xA7" "b" + std::string(kGlyphWatching)
                                : e.marks.nicked && e.priority == 4 ? "\xC2\xA7" "5" + std::string(kGlyphNicked)
                                                                    : "\xC2\xA7" "e" + std::string(tierGlyph(Tier::High));
        line += (i ? " \xC2\xA7" "8\xC2\xB7 " : " ") + shape + " \xC2\xA7" "f" + e.name + " \xC2\xA7" "8(" + e.reason + ")";
    }
    if (b.entries.size() > shown) line += " \xC2\xA7" "7+" + std::to_string(b.entries.size() - shown);
    return line;
}

bool BriefingClock::due(const RuntimeState& s) {
    if (s.matchCount != briefedMatch) {
        briefedMatch = s.matchCount;
        dueMs = s.matchStartedMs + 3000.0;
    }
    if (dueMs <= 0.0 || s.lastTimeMs < dueMs) return false;
    dueMs = -1.0;
    return s.inMatch;
}

bool highlightStyle(const std::vector<RuntimePlayer>& players, int entityId, const HighlightSettings& hs,
                    const HighlightColors& colors, HighlightStyle& s) {
    const float threshold = hs.threshold;
    for (const RuntimePlayer& r : players) {
        if (r.entityId != entityId || !r.present || r.local) continue;
        if (r.exempt) return false;   // exempt players are never highlighted
        const bool confirmed = hs.confirmedToo && r.confirmed;
        if (r.suspicion < threshold && !confirmed) return false;
        const Tier tier = tierOf(r.suspicion);
        int severityRgb = 0, verdictRgb = 0;
        colors(r.suspicion, severityRgb, verdictRgb);
        // Outline: the verdict color for a confirmed player, otherwise Vigil's severity color.
        // Marker ring: always Vigil's confidence (as on the halo); the glyph shows the verdict.
        s.rgb = confirmed ? verdictRgb : severityRgb;
        s.ringRgb = severityRgb;
        const float k = std::clamp((r.suspicion - threshold) / std::max(1.f, 100.f - threshold), 0.f, 1.f);
        s.fillAlpha = hs.fill ? 0.06f + 0.08f * k : 0.f;
        s.marker = hs.markers;
        s.tier = tier == Tier::Critical ? 3 : tier == Tier::High ? 2 : tier == Tier::Elevated ? 1 : 0;
        s.confidence = r.suspicion;
        s.confirmed = confirmed;
        s.verdictRgb = verdictRgb;
        return true;
    }
    return false;
}

const RuntimePlayer* highlightTrigger(const std::vector<RuntimePlayer>& players, float threshold, bool confirmedToo) {
    for (const RuntimePlayer& r : players) {
        if (!r.present || r.local) continue;
        if (r.suspicion >= threshold || (confirmedToo && r.confirmed)) return &r;
    }
    return nullptr;
}

std::string resolvePlayer(const std::vector<RuntimePlayer>& players, const std::string& lowerName) {
    for (const RuntimePlayer& r : players) {
        if (lowerAscii(r.name) == lowerName) return r.key;
    }
    return {};
}

}  // namespace vigil::game
