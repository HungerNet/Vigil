#include "runtime_reference.h"

#include "../../src/core/json.h"
#include "../../src/game/alerts.h"

#include <algorithm>
#include <cstdio>
#include <vector>

namespace vigil::shadow::reference {

using namespace vigil::game;

namespace {

// ── Pre-switch src/game/alerts.cpp (verbatim) ────────────────────────────────────────────────

const char* severityColor(float confidence) {
    if (confidence >= 90.f) return "red";
    if (confidence >= 75.f) return "gold";
    return "yellow";
}

std::string buildAlertJson(const detection::Alert& alert, const std::string& checkName, bool clickToReport, const ChatMarks& marks) {
    using json::Value;
    char pct[16];
    std::snprintf(pct, sizeof(pct), "%.0f%%", alert.confidence);

    Value hover = Value::object();
    hover["text"] = Value("");
    Value& hx = hover["extra"];
    hx = Value::array();
    auto add = [](Value& arr, const std::string& text, const char* color, bool bold = false) {
        Value v = Value::object();
        v["text"] = Value(text);
        v["color"] = Value(color);
        if (bold) v["bold"] = Value(true);
        arr.push(std::move(v));
    };
    add(hx, checkName, "blue", true);
    add(hx, "  " + std::string(pct) + " confidence\n", severityColor(alert.confidence));
    if (marks.confirmed) add(hx, "\xE2\x9C\x96 Confirmed by you\n", "light_purple");
    else if (marks.watched) add(hx, "\xE2\x97\x8E On your watchlist\n", "aqua");
    for (std::size_t i = 0; i < alert.reasons.size(); ++i) {
        add(hx, std::string(i == 0 ? "\n" : "") + "\xE2\x80\xA2 " + alert.reasons[i] + "\n", i == 0 ? "white" : "gray");
    }
    add(hx, clickToReport ? "\nClick to report with /wdr " + alert.name : "\nOpen /vigil for the full evidence", "dark_gray");

    Value root = Value::object();
    root["text"] = Value("");
    Value& ex = root["extra"];
    ex = Value::array();
    add(ex, "[", "dark_gray");
    add(ex, "Vigil", "blue");
    add(ex, "] ", "dark_gray");
    // Shapes first, so the line reads without color.
    if (marks.confirmed) add(ex, "\xE2\x9C\x96 ", "light_purple");
    else if (marks.watched) add(ex, "\xE2\x97\x8E ", "aqua");
    if (!marks.glyph.empty()) add(ex, marks.glyph + " ", severityColor(alert.confidence));
    add(ex, alert.name, "white");
    add(ex, " \xC2\xB7 ", "dark_gray");
    add(ex, checkName + " ", "gray");
    add(ex, pct, severityColor(alert.confidence));
    Value he = Value::object();
    he["action"] = Value("show_text");
    he["value"] = hover;
    root["hoverEvent"] = he;
    if (clickToReport) {
        Value ce = Value::object();
        ce["action"] = Value("run_command");
        ce["value"] = Value("/wdr " + alert.name);
        root["clickEvent"] = ce;
    } else {
        Value ce = Value::object();
        ce["action"] = Value("run_command");
        ce["value"] = Value("/vigil " + alert.name);
        root["clickEvent"] = ce;
    }
    return json::write(root, -1);
}

std::string buildAlertLegacy(const detection::Alert& alert, const std::string& checkName, const ChatMarks& marks) {
    char pct[16];
    std::snprintf(pct, sizeof(pct), "%.0f%%", alert.confidence);
    std::string shapes;
    if (marks.confirmed) shapes += "\xC2\xA7" "d\xE2\x9C\x96 ";
    else if (marks.watched) shapes += "\xC2\xA7" "b\xE2\x97\x8E ";
    if (!marks.glyph.empty()) shapes += "\xC2\xA7" "e" + marks.glyph + " ";
    return chatPrefix() + shapes + "\xC2\xA7" "f" + alert.name + " \xC2\xA7" "8\xC2\xB7 \xC2\xA7" "7" + checkName + " \xC2\xA7" "e" + pct;
}

// ── Pre-switch Runtime::dispatchAlerts (the check name and the marks) ───────────────────────

std::string checkNameOf(const detection::Engine& e, const detection::Alert& a) {
    const auto& checks = e.checks();
    return (a.check >= 0 && a.check < static_cast<int>(checks.size())) ? checks[a.check]->name() : "Check";
}

ChatMarks chatMarksOf(const detection::Engine& e, const detection::Alert& a) {
    ChatMarks cm;
    cm.glyph = tierGlyph(tierOf(a.confidence));
    cm.confirmed = e.marks().confirmed(a.playerKey);
    cm.watched = e.marks().watched(a.playerKey);
    return cm;
}

// ── Pre-switch src/game/chat_language.cpp (identity::Service -> NickLookup) ──────────────────

PlayerMarks marksOf(const detection::Engine& e, const std::string& key, const NickLookup& nicks) {
    PlayerMarks m;
    m.watched = e.marks().watched(key);
    m.confirmed = e.marks().confirmed(key);
    m.exempt = e.marks().exempt(key);
    NickInfo ip;
    m.nicked = nicks && nicks(key, ip) && ip.nicked;
    return m;
}

Briefing buildBriefing(const detection::Engine& e, const NickLookup& nicks) {
    Briefing b;
    for (const auto& r : e.session().players()) {
        if (r.local || !e.inThisGame(r) || !r.participant) continue;
        ++b.players;
        BriefingEntry be;
        be.key = r.key;
        be.name = r.name;
        be.suspicion = r.suspicion;
        be.marks = marksOf(e, r.key, nicks);
        if (be.marks.exempt) continue;   // the user decided this player isn't worth judging
        if (be.marks.confirmed) {
            be.priority = 0;
            be.reason = "Confirmed by you";
            if (const detection::Mark* m = e.marks().find(r.key)) {
                if (!m->reasons.empty()) be.reason += " \xC2\xB7 " + m->reasons.front();
            }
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
            NickInfo ip;
            if (nicks) nicks(r.key, ip);
            be.reason = !ip.realName.empty() ? "Nicked \xC2\xB7 likely " + ip.realName
                      : ip.candidates.size() == 1 ? "Nicked \xC2\xB7 likely " + ip.candidates.front() : "Nicked";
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

// minecraft_util.cpp's LowerAscii.
std::string lowerAscii(std::string s) {
    for (char& c : s) {
        if (c >= 'A' && c <= 'Z') c = static_cast<char>(c - 'A' + 'a');
    }
    return s;
}

}  // namespace

std::string alertJson(const detection::Engine& e, const detection::Alert& a, bool clickToReport) {
    return buildAlertJson(a, checkNameOf(e, a), clickToReport, chatMarksOf(e, a));
}

std::string alertLegacy(const detection::Engine& e, const detection::Alert& a) {
    return buildAlertLegacy(a, checkNameOf(e, a), chatMarksOf(e, a));
}

// Pre-switch Runtime::announceMatch's line.
std::string briefingLine(const detection::Engine& e, const NickLookup& nicks) {
    const Briefing b = buildBriefing(e, nicks);
    if (b.entries.empty()) return {};
    std::string line = chatPrefix() + "\xC2\xA7" "7Match briefing \xC2\xB7 " + std::to_string(b.players) + " players:";
    const std::size_t shown = std::min<std::size_t>(4, b.entries.size());
    for (std::size_t i = 0; i < shown; ++i) {
        const BriefingEntry& be = b.entries[i];
        const std::string shape = be.marks.confirmed ? "\xC2\xA7" "d" + std::string(kGlyphConfirmed)
                                : be.marks.watched ? "\xC2\xA7" "b" + std::string(kGlyphWatching)
                                : be.marks.nicked && be.priority == 4 ? "\xC2\xA7" "5" + std::string(kGlyphNicked)
                                                                      : "\xC2\xA7" "e" + std::string(tierGlyph(Tier::High));
        line += (i ? " \xC2\xA7" "8\xC2\xB7 " : " ") + shape + " \xC2\xA7" "f" + be.name + " \xC2\xA7" "8(" + be.reason + ")";
    }
    if (b.entries.size() > shown) line += " \xC2\xA7" "7+" + std::to_string(b.entries.size() - shown);
    return line;
}

// Pre-switch Runtime::announceMatch's clock.
bool BriefingClock::due(const detection::Engine& e) {
    const auto& m = e.match();
    if (m.matchCount() != briefedMatch) {
        briefedMatch = m.matchCount();
        dueMs = m.matchStartedMs() + 3000.0;
    }
    if (dueMs <= 0.0 || e.lastTimeMs() < dueMs) return false;
    dueMs = -1.0;
    return m.inMatch();
}

// Pre-switch Runtime::onRenderEntities' callback.
bool highlightStyle(const detection::Engine& e, int entityId, const HighlightSettings& hs, const HighlightColors& colors, HighlightStyle& s) {
    const float threshold = hs.threshold;
    for (const auto& r : e.session().players()) {
        if (r.entityId != entityId || !r.present || r.local) continue;
        if (e.marks().exempt(r.key)) return false;   // exempt players are never highlighted
        const bool confirmed = hs.confirmedToo && e.marks().confirmed(r.key);
        if (r.suspicion < threshold && !confirmed) return false;
        const Tier tier = tierOf(r.suspicion);
        int severityRgb = 0, verdictRgb = 0;
        colors(r.suspicion, severityRgb, verdictRgb);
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

// Pre-switch Runtime::ensureHooks' loop.
std::string highlightTrigger(const detection::Engine& e, float threshold, bool confirmedToo) {
    for (const auto& r : e.session().players()) {
        if (!r.present || r.local) continue;
        if (r.suspicion >= threshold || (confirmedToo && e.marks().confirmed(r.key))) return r.key + " " + r.name;
    }
    return {};
}

// Pre-switch Runtime::runCommand's loop.
std::string resolvePlayer(const detection::Engine& e, const std::string& lowerName) {
    for (const auto& r : e.session().players()) {
        if (lowerAscii(r.name) == lowerName) return r.key;
    }
    return {};
}

}  // namespace vigil::shadow::reference
