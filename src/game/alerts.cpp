#include "alerts.h"

#include "../core/json.h"
#include "chat_language.h"

#include <cstdio>

namespace vigil::game {
namespace {

const char* severityColor(float confidence) {
    if (confidence >= 90.f) return "red";
    if (confidence >= 75.f) return "gold";
    return "yellow";
}

}  // namespace

std::string chatPrefix() { return "\xC2\xA7" "8[\xC2\xA7" "9Vigil\xC2\xA7" "8] \xC2\xA7" "r"; }

ChatMarks alertMarks(const shadow::RuntimeAlert& alert) {
    ChatMarks cm;
    cm.glyph = tierGlyph(tierOf(alert.confidence));
    cm.confirmed = alert.confirmed;
    cm.watched = alert.watched;
    return cm;
}

std::string buildAlertJson(const shadow::RuntimeAlert& alert, bool clickToReport, const ChatMarks& marks) {
    using json::Value;
    const std::string& checkName = alert.checkName;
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

std::string buildAlertLegacy(const shadow::RuntimeAlert& alert, const ChatMarks& marks) {
    const std::string& checkName = alert.checkName;
    char pct[16];
    std::snprintf(pct, sizeof(pct), "%.0f%%", alert.confidence);
    std::string shapes;
    if (marks.confirmed) shapes += "\xC2\xA7" "d\xE2\x9C\x96 ";
    else if (marks.watched) shapes += "\xC2\xA7" "b\xE2\x97\x8E ";
    if (!marks.glyph.empty()) shapes += "\xC2\xA7" "e" + marks.glyph + " ";
    return chatPrefix() + shapes + "\xC2\xA7" "f" + alert.name + " \xC2\xA7" "8\xC2\xB7 \xC2\xA7" "7" + checkName + " \xC2\xA7" "e" + pct;
}

}  // namespace vigil::game
