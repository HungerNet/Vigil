// VigilPreview --gallery (gallery.h): the scene language with the C++ toolkit. Every rule here mirrors
// rust/crates/vigil-ui/src/gallery.rs line for line — the parse, the frame loop and each call — so a
// scene issues the same toolkit calls in the same order in both languages.

#include "gallery.h"

#include "../../src/ui/anim.h"
#include "../../src/ui/font.h"
#include "../../src/ui/gfx.h"
#include "../../src/ui/icons.h"
#include "../../src/ui/theme.h"
#include "../../src/ui/widgets.h"

#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#include <GL/gl.h>

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fstream>
#include <map>
#include <sstream>
#include <unordered_map>

namespace vigil::preview {

using namespace vigil::ui;

namespace {

const std::vector<std::pair<const char*, const char*>> kSignatures = {
    {"rect", "ffffC"},      {"round", "fffffC"},       {"vgrad", "fffffCC"},      {"hgrad", "fffffCC"},     {"stroke", "ffffffC"},
    {"shadow", "ffffffCff"},{"circle", "fffC"},        {"ring", "ffffC"},         {"arc", "ffffffCb"},      {"line", "fffffCb"},
    {"polyline", "fCbP"},   {"polygon", "CP"},         {"area", "fCCP"},          {"diamond", "fffC"},      {"clip", "ffff"},
    {"unclip", ""},         {"alpha", "f"},            {"unalpha", ""},           {"offset", "ff"},         {"unoffset", ""},
    {"backdrop", "ffC"},    {"image", "ffffffffC"},    {"disc", "fffffffC"},      {"text", "TffAfCS"},      {"wrapped", "TffffiCS"},
    {"measure", "TffCS"},   {"icon", "NfffCf"},        {"icons", "ffffiCf"},      {"logo", "fffCC"},        {"card", "ffffbf"},
    {"divider", "fff"},     {"header", "ffSS"},        {"chip", "ffffCbS"},       {"keycap", "ffffS"},      {"statusdot", "ffCb"},
    {"confidence", "Ifffffb"}, {"meter", "fffffC"},    {"empty", "ffffNSS"},      {"button", "IffffKnS"},   {"iconbutton", "IffffNbS"},
    {"toggle", "Iffffb"},   {"slider", "Iffffdddddb"}, {"segmented", "IffffiL"},  {"tabs", "IffiL"},        {"dropdown", "IffffiL"},
    {"textfield", "IffffNbiSS"}, {"keybind", "Iffffi"}, {"info", "IffS"},         {"numberbox", "IIffffddddSb"},
    {"tooltip", "IffffS"},  {"scroll", "Iffff"},       {"endscroll", "Ifffff"},
};

const char* const kRoles[] = {"backdropTint", "windowTop", "windowBottom", "rail", "surface", "surfaceRaised", "surfaceHover", "inset",
                              "border", "borderStrong", "divider", "highlight", "text", "textMuted", "textFaint", "textOnAccent",
                              "accent", "accentSoft", "sevClear", "sevNotice", "sevAlert", "sevCritical", "verdict", "chart0",
                              "chart1", "chart2", "chart3", "chart4", "chart5"};

const char* const kIconNames[] = {
    "Overview", "Players", "Checks", "Utilities", "Settings", "Status", "Evidence", "Identity", "Combat", "Movement", "World", "KillAura",
    "Reach", "AutoClicker", "Velocity", "AutoBlock", "Speed", "BHop", "NoSlow", "KeepY", "FlatScaffold", "LegitScaff", "Chat", "Shop",
    "Party", "Queue", "Search", "Info", "Reset", "ChevronRight", "ChevronDown", "ChevronLeft", "Back", "ArrowRight", "Close", "Check",
    "Warning", "Clock", "Pin", "Export", "Folder", "Bell", "Palette", "Database", "Pulse", "Target", "Filter", "Plus", "Minus", "Dot",
    "Bolt", "Spark", "Report", "Layers", "Keyboard", "Copy", "Eye", "TrendUp", "TrendDown", "Globe", "Play", "Plug", "Chip", "Mask",
    "Shield", "ShieldCheck", "Bot", "History", "Records", "Save", "Import", "Exempt", "UserPlus", "Sound", "More", "Trash", "Edit",
    "Accessibility"};
constexpr int kIconCount = static_cast<int>(sizeof(kIconNames) / sizeof(kIconNames[0]));

bool styleByName(const std::string& n, TextStyle& out) {
    static const std::map<std::string, TextStyle> m = {
        {"Overline", type::Overline}, {"Caption", type::Caption},         {"Small", type::Small},
        {"SmallStrong", type::SmallStrong}, {"Body", type::Body},         {"BodyStrong", type::BodyStrong},
        {"Label", type::Label},       {"Title", type::Title},             {"Heading", type::Heading},
        {"Hero", type::Hero},         {"Metric", type::Metric},           {"Mono", type::Mono},
        {"Wordmark", type::Wordmark}, {"Numeric", type::Numeric},         {"NumericLarge", type::NumericLarge},
        {"NumericCaption", type::NumericCaption}};
    auto it = m.find(n);
    if (it == m.end()) return false;
    out = it->second;
    return true;
}

struct ColorSpec {
    int kind = 0;   // 0 role, 1 severity, 2 hex
    std::string role;
    float severity = 0.f;
    Color hex;
    bool hasAlpha = false;
    float alpha = 1.f;
};

Color roleColor(const Theme& t, const std::string& n) {
    if (n == "backdropTint") return t.backdropTint;
    if (n == "windowTop") return t.windowTop;
    if (n == "windowBottom") return t.windowBottom;
    if (n == "rail") return t.rail;
    if (n == "surface") return t.surface;
    if (n == "surfaceRaised") return t.surfaceRaised;
    if (n == "surfaceHover") return t.surfaceHover;
    if (n == "inset") return t.inset;
    if (n == "border") return t.border;
    if (n == "borderStrong") return t.borderStrong;
    if (n == "divider") return t.divider;
    if (n == "highlight") return t.highlight;
    if (n == "text") return t.text;
    if (n == "textMuted") return t.textMuted;
    if (n == "textFaint") return t.textFaint;
    if (n == "textOnAccent") return t.textOnAccent;
    if (n == "accent") return t.accent;
    if (n == "accentSoft") return t.accentSoft();
    if (n == "sevClear") return t.sevClear;
    if (n == "sevNotice") return t.sevNotice;
    if (n == "sevAlert") return t.sevAlert;
    if (n == "sevCritical") return t.sevCritical;
    if (n == "verdict") return t.verdict;
    if (n == "chart0") return t.chart[0];
    if (n == "chart1") return t.chart[1];
    if (n == "chart2") return t.chart[2];
    if (n == "chart3") return t.chart[3];
    if (n == "chart4") return t.chart[4];
    return t.chart[5];
}

Color resolve(const ColorSpec& c, const Theme& t) {
    const Color base = c.kind == 0 ? roleColor(t, c.role) : c.kind == 1 ? t.severity(c.severity) : c.hex;
    return c.hasAlpha ? base.alpha(c.alpha) : base;
}

struct Val {
    char kind = 0;
    float f = 0.f;
    double d = 0.0;
    int i = 0;
    bool b = false;
    ColorSpec c;
    std::string s;
    Id id = 0;
    bool hasIcon = false;
    Icon icon = Icon::Info;
    TextStyle style;
    Align align = Align::Left;
    ButtonKind buttonKind = ButtonKind::Secondary;
    std::vector<std::string> list;
    std::vector<Point> points;
};

struct Token {
    std::string text;
    bool quoted = false;
};

bool tokenize(const std::string& line, std::vector<Token>& out, std::string& err) {
    std::size_t i = 0;
    while (i < line.size()) {
        const char c = line[i];
        if (c == ' ' || c == '\t' || c == '\r') { ++i; continue; }
        if (c == '#') break;
        if (c == '"') {
            std::string s;
            ++i;
            for (;;) {
                if (i >= line.size()) { err = "unterminated string"; return false; }
                const char d = line[i];
                if (d == '"') { ++i; break; }
                if (d == '\\') {
                    if (i + 1 >= line.size()) { err = "bad escape"; return false; }
                    const char e = line[i + 1];
                    if (e == '"' || e == '\\') { s.push_back(e); i += 2; }
                    else if (e == 'n') { s.push_back('\n'); i += 2; }
                    else if (e == 'x') {
                        if (i + 4 > line.size() || !std::isxdigit(static_cast<unsigned char>(line[i + 2])) ||
                            !std::isxdigit(static_cast<unsigned char>(line[i + 3]))) { err = "bad escape"; return false; }
                        s.push_back(static_cast<char>(std::stoi(line.substr(i + 2, 2), nullptr, 16)));
                        i += 4;
                    } else { err = "bad escape"; return false; }
                    continue;
                }
                s.push_back(d);
                ++i;
            }
            out.push_back({s, true});
            continue;
        }
        const std::size_t start = i;
        while (i < line.size() && line[i] != ' ' && line[i] != '\t' && line[i] != '\r') ++i;
        out.push_back({line.substr(start, i - start), false});
    }
    return true;
}

// [-]digits[.digits], at most 32 characters (the Rust interpreter accepts exactly this).
bool number(const std::string& t, double& out) {
    if (t.empty() || t.size() > 32) return false;
    std::size_t k = t[0] == '-' ? 1 : 0;
    const std::size_t dot = t.find('.', k);
    auto digits = [&](std::size_t a, std::size_t b) {
        if (a >= b) return false;
        for (std::size_t j = a; j < b; ++j) if (t[j] < '0' || t[j] > '9') return false;
        return true;
    };
    if (dot == std::string::npos) { if (!digits(k, t.size())) return false; }
    else if (!digits(k, dot) || !digits(dot + 1, t.size())) return false;
    out = std::strtod(t.c_str(), nullptr);
    return std::fabs(out) <= 100000.0;  // bounded, so every derived count and cast stays in range
}

bool integer(const std::string& t, int& out) {
    std::size_t k = !t.empty() && t[0] == '-' ? 1 : 0;
    if (t.size() == k || t.size() - k > 9) return false;
    for (std::size_t j = k; j < t.size(); ++j) if (t[j] < '0' || t[j] > '9') return false;
    out = std::atoi(t.c_str());
    return true;
}

bool color(const std::string& t, ColorSpec& out, std::string& err) {
    std::string base = t;
    const std::size_t at = t.find('@');
    if (at != std::string::npos) {
        double a = 0.0;
        if (!number(t.substr(at + 1), a)) { err = "not a number: " + t.substr(at + 1); return false; }
        out.hasAlpha = true;
        out.alpha = static_cast<float>(a);
        base = t.substr(0, at);
    }
    if (base.rfind("rgb:", 0) == 0) {
        const std::string h = base.substr(4);
        bool ok = h.size() == 6 || h.size() == 8;
        for (char c : h) ok = ok && std::isxdigit(static_cast<unsigned char>(c));
        if (!ok) { err = "bad color: " + t; return false; }
        const std::uint32_t v = static_cast<std::uint32_t>(std::stoul(h, nullptr, 16));
        out.kind = 2;
        out.hex = h.size() == 6 ? Color::hex(v, 1.f) : Color::hex(v >> 8, static_cast<float>(v & 0xFF) / 255.f);
        return true;
    }
    if (base.rfind("sev:", 0) == 0) {
        double v = 0.0;
        if (!number(base.substr(4), v)) { err = "not a number: " + base.substr(4); return false; }
        out.kind = 1;
        out.severity = static_cast<float>(v);
        return true;
    }
    for (const char* r : kRoles) {
        if (base == r) { out.kind = 0; out.role = base; return true; }
    }
    err = "unknown color: " + t;
    return false;
}

bool iconByName(const std::string& n, Icon& out) {
    for (int i = 0; i < kIconCount; ++i) {
        if (n == kIconNames[i]) { out = static_cast<Icon>(i); return true; }
    }
    return false;
}

bool arg(char kind, const Token& tok, Val& v, std::string& err) {
    const std::string& t = tok.text;
    v.kind = kind;
    auto word = [&]() { if (tok.quoted) { err = "unexpected string \"" + t + "\""; return false; } return true; };
    switch (kind) {
        case 'f': { double d = 0.0; if (!word()) return false; if (!number(t, d)) { err = "not a number: " + t; return false; } v.f = static_cast<float>(d); return true; }
        case 'd': { if (!word()) return false; if (!number(t, v.d)) { err = "not a number: " + t; return false; } return true; }
        case 'i': { if (!word()) return false; if (!integer(t, v.i)) { err = "not an integer: " + t; return false; } return true; }
        case 'b': { if (!word()) return false; if (t != "0" && t != "1") { err = "not 0/1: " + t; return false; } v.b = t == "1"; return true; }
        case 'C': { if (!word()) return false; return color(t, v.c, err); }
        case 'S': { if (!tok.quoted) { err = "expected a string, got " + t; return false; } v.s = t; return true; }
        case 'I': v.id = hashId(t); return true;
        case 'N': if (!iconByName(t, v.icon)) { err = "unknown icon: " + t; return false; } v.hasIcon = true; return true;
        case 'n':
            if (t == "-") { v.hasIcon = false; return true; }
            if (!iconByName(t, v.icon)) { err = "unknown icon: " + t; return false; }
            v.hasIcon = true;
            return true;
        case 'T': if (!styleByName(t, v.style)) { err = "unknown style: " + t; return false; } return true;
        case 'A':
            if (t == "left") v.align = Align::Left;
            else if (t == "center") v.align = Align::Center;
            else if (t == "right") v.align = Align::Right;
            else { err = "unknown alignment: " + t; return false; }
            return true;
        case 'K':
            if (t == "Primary") v.buttonKind = ButtonKind::Primary;
            else if (t == "Secondary") v.buttonKind = ButtonKind::Secondary;
            else if (t == "Ghost") v.buttonKind = ButtonKind::Ghost;
            else if (t == "Danger") v.buttonKind = ButtonKind::Danger;
            else { err = "unknown button kind: " + t; return false; }
            return true;
        case 'L': {
            if (!tok.quoted) { err = "expected a string, got " + t; return false; }
            std::size_t a = 0;
            for (;;) {
                const std::size_t b = t.find('|', a);
                v.list.push_back(t.substr(a, b == std::string::npos ? std::string::npos : b - a));
                if (b == std::string::npos) break;
                a = b + 1;
            }
            return true;
        }
        default: err = "bad signature"; return false;
    }
}

enum class Ev { Mouse, Press, Release, RPress, Wheel, Key, Char, Tab, BackTab, Theme, Motion };
struct Event {
    int frame = 0;
    Ev kind = Ev::Press;
    float x = 0.f, y = 0.f;
    int i = 0;
    bool ctrl = false, shift = false;
};

struct Call {
    std::string name;
    std::vector<Val> args;
};

struct Scene {
    int w = 0, h = 0, frames = 30;
    double start = 1.0, step = 1.0 / 60.0;
    float motion = 1.f;
    bool focusRing = false;
    std::vector<int> captures;
    std::vector<Event> events;
    std::vector<Call> calls;
};

bool parseScene(const std::string& text, Scene& s, std::string& err) {
    std::size_t a = 0;
    int lineNo = 0;
    while (a <= text.size()) {
        std::size_t b = text.find('\n', a);
        if (b == std::string::npos) b = text.size();
        const std::string line = text.substr(a, b - a);
        a = b + 1;
        ++lineNo;
        auto fail = [&](const std::string& e) { err = "line " + std::to_string(lineNo) + ": " + e; return false; };
        std::vector<Token> toks;
        std::string terr;
        if (!tokenize(line, toks, terr)) return fail(terr);
        if (toks.empty()) { if (b == text.size()) break; continue; }
        if (toks[0].quoted) return fail("a line starts with a string");
        const std::string& op = toks[0].text;
        auto count = [&](std::size_t c) { return toks.size() == c; };
        auto num = [&](std::size_t k, double& out) { return k < toks.size() && number(toks[k].text, out); };
        auto in = [&](std::size_t k, int& out) { return k < toks.size() && integer(toks[k].text, out); };
        if (op == "size") {
            if (!count(3) || !in(1, s.w) || !in(2, s.h)) return fail("expected 2 arguments");
            if (s.w < 1 || s.h < 1 || s.w > 4096 || s.h > 4096) return fail("size out of range");
        } else if (op == "frames") {
            if (!count(2) || !in(1, s.frames)) return fail("expected 1 arguments");
            if (s.frames < 1 || s.frames > 2000) return fail("frames out of range");
        } else if (op == "start") {
            if (!count(2) || !num(1, s.start)) return fail("expected 1 arguments");
        } else if (op == "step") {
            if (!count(2) || !num(1, s.step)) return fail("expected 1 arguments");
        } else if (op == "motion") {
            double m = 0.0;
            if (!count(2) || !num(1, m)) return fail("expected 1 arguments");
            s.motion = static_cast<float>(m);
        } else if (op == "focusring") {
            if (!count(1)) return fail("expected 0 arguments");
            s.focusRing = true;
        } else if (op == "capture") {
            int c = 0;
            if (!count(2) || !in(1, c)) return fail("expected 1 arguments");
            s.captures.push_back(c);
        } else if (op == "at") {
            Event e;
            if (!in(1, e.frame) || toks.size() < 3) return fail("missing argument");
            const std::string& k = toks[2].text;
            double v = 0.0, v2 = 0.0;
            if (k == "mouse") { if (!count(5) || !num(3, v) || !num(4, v2)) return fail("expected x y"); e.kind = Ev::Mouse; e.x = static_cast<float>(v); e.y = static_cast<float>(v2); }
            else if (k == "press") e.kind = Ev::Press;
            else if (k == "release") e.kind = Ev::Release;
            else if (k == "rpress") e.kind = Ev::RPress;
            else if (k == "wheel") { if (!count(4) || !num(3, v)) return fail("expected a number"); e.kind = Ev::Wheel; e.x = static_cast<float>(v); }
            else if (k == "key") {
                if (!in(3, e.i)) return fail("expected a key code");
                for (std::size_t j = 4; j < toks.size(); ++j) {
                    if (toks[j].text == "ctrl") e.ctrl = true;
                    else if (toks[j].text == "shift") e.shift = true;
                    else return fail("key modifiers are ctrl and shift");
                }
                e.kind = Ev::Key;
            }
            else if (k == "char") { if (!count(4) || !in(3, e.i)) return fail("expected a code"); e.kind = Ev::Char; }
            else if (k == "tab") e.kind = Ev::Tab;
            else if (k == "backtab") e.kind = Ev::BackTab;
            else if (k == "theme") { if (!count(4) || !in(3, e.i)) return fail("expected a theme"); e.kind = Ev::Theme; }
            else if (k == "motion") { if (!count(4) || !num(3, v)) return fail("expected a number"); e.kind = Ev::Motion; e.x = static_cast<float>(v); }
            else return fail("unknown event " + k);
            s.events.push_back(e);
        } else {
            const char* sig = nullptr;
            for (const auto& [n, sg] : kSignatures) if (op == n) sig = sg;
            if (!sig) return fail("unknown call " + op);
            Call c;
            c.name = op;
            std::size_t k = 1;
            for (const char* p = sig; *p; ++p) {
                if (*p == 'P') {
                    const std::size_t rest = toks.size() - k;
                    if (rest == 0 || rest % 2 != 0 || rest / 2 > 256) return fail("expected x y pairs");
                    Val v;
                    v.kind = 'P';
                    for (; k < toks.size(); k += 2) {
                        Val x, y;
                        std::string e2;
                        if (!arg('f', toks[k], x, e2) || !arg('f', toks[k + 1], y, e2)) return fail(e2);
                        v.points.push_back({x.f, y.f});
                    }
                    c.args.push_back(std::move(v));
                    break;
                }
                if (k >= toks.size()) return fail(op + ": missing argument");
                Val v;
                std::string e2;
                if (!arg(*p, toks[k], v, e2)) return fail(e2);
                c.args.push_back(std::move(v));
                ++k;
            }
            if (k != toks.size()) return fail(op + ": too many arguments");
            s.calls.push_back(std::move(c));
        }
        if (b == text.size()) break;
    }
    if (s.w == 0) { err = "no size line"; return false; }
    if (s.captures.empty()) s.captures.push_back(s.frames - 1);
    for (int c : s.captures) if (c < 0 || c >= s.frames) { err = "a capture is outside the frames"; return false; }
    return true;
}

struct State {
    std::unordered_map<Id, bool> bools;
    std::unordered_map<Id, double> doubles;
    std::unordered_map<Id, int> ints;
    std::unordered_map<Id, std::string> strings;
};

void call(Ui& ui, State& st, const Call& c, unsigned int texture) {
    const auto& a = c.args;
    const Theme t = ui.th();
    auto f = [&](std::size_t i) { return a[i].f; };
    auto col = [&](std::size_t i) { return resolve(a[i].c, t); };
    auto rect = [&](std::size_t i) { return Rect{a[i].f, a[i + 1].f, a[i + 2].f, a[i + 3].f}; };
    const std::string& n = c.name;
    if (n == "rect") ui.r.rect(rect(0), col(4));
    else if (n == "round") ui.r.roundRect(rect(0), f(4), col(5));
    else if (n == "vgrad") ui.r.roundRectGradient(rect(0), f(4), col(5), col(6));
    else if (n == "hgrad") ui.r.roundRectHGradient(rect(0), f(4), col(5), col(6));
    else if (n == "stroke") ui.r.roundRectStroke(rect(0), f(4), f(5), col(6));
    else if (n == "shadow") ui.r.shadow(rect(0), f(4), f(5), col(6), f(7), f(8));
    else if (n == "circle") ui.r.circle(f(0), f(1), f(2), col(3));
    else if (n == "ring") ui.r.ring(f(0), f(1), f(2), f(3), col(4));
    else if (n == "arc") ui.r.arc(f(0), f(1), f(2), f(3), f(4), f(5), col(6), a[7].b);
    else if (n == "line") ui.r.line(f(0), f(1), f(2), f(3), f(4), col(5), a[6].b);
    else if (n == "polyline") ui.r.polyline(a[3].points, f(0), col(1), a[2].b);
    else if (n == "polygon") ui.r.polygon(a[1].points, col(0));
    else if (n == "area") ui.r.areaUnder(a[3].points, f(0), col(1), col(2));
    else if (n == "diamond") ui.r.diamond(f(0), f(1), f(2), col(3));
    else if (n == "clip") ui.r.pushClip(rect(0));
    else if (n == "unclip") ui.r.popClip();
    else if (n == "alpha") ui.r.pushAlpha(f(0));
    else if (n == "unalpha") ui.r.popAlpha();
    else if (n == "offset") ui.r.pushOffset(f(0), f(1));
    else if (n == "unoffset") ui.r.popOffset();
    else if (n == "backdrop") ui.r.backdrop(f(0), f(1), col(2));
    else if (n == "image") ui.r.image(texture, rect(0), f(4), f(5), f(6), f(7), col(8));
    else if (n == "disc") ui.r.imageDisc(texture, f(0), f(1), f(2), f(3), f(4), f(5), f(6), col(7));
    else if (n == "text") ui.fonts.draw(ui.r, a[0].style, f(1), f(2), a[6].s, col(5), a[3].align, f(4));
    else if (n == "wrapped") ui.fonts.drawWrapped(ui.r, a[0].style, f(1), f(2), f(3), a[7].s, col(6), f(4), a[5].i);
    else if (n == "measure") {
        ui.fonts.draw(ui.r, a[0].style, f(1), f(2), a[4].s, col(3), Align::Left, 0.f);
        const float w = ui.fonts.width(a[0].style, a[4].s);
        const float lh = ui.fonts.lineHeight(a[0].style);
        ui.r.rect({f(1), f(2) + lh, w, 1.f}, col(3));
    }
    else if (n == "icon") drawIcon(ui.r, a[0].icon, f(1), f(2), f(3), col(4), f(5));
    else if (n == "icons") {
        const int cols = std::max(a[4].i, 1);
        for (int i = 0; i < kIconCount; ++i) {
            const float x = f(0) + static_cast<float>(i % cols) * (f(2) + f(3));
            const float y = f(1) + static_cast<float>(i / cols) * (f(2) + f(3));
            drawIcon(ui.r, static_cast<Icon>(i), x, y, f(2), col(5), f(6));
        }
    }
    else if (n == "logo") drawLogo(ui.r, f(0), f(1), f(2), col(3), col(4));
    else if (n == "card") card(ui, rect(0), a[4].b, f(5));
    else if (n == "divider") divider(ui, f(0), f(1), f(2));
    else if (n == "header") sectionHeader(ui, f(0), f(1), a[2].s, a[3].s);
    else if (n == "chip") chip(ui, rect(0), a[6].s, col(4), a[5].b);
    else if (n == "keycap") keycap(ui, rect(0), a[4].s);
    else if (n == "statusdot") statusDot(ui, f(0), f(1), col(2), a[3].b);
    else if (n == "confidence") confidenceRing(ui, a[0].id, f(1), f(2), f(3), f(4), f(5), a[6].b);
    else if (n == "meter") meter(ui, rect(0), f(4), col(5));
    else if (n == "empty") emptyState(ui, rect(0), a[4].icon, a[5].s, a[6].s);
    else if (n == "button") button(ui, a[0].id, rect(1), a[7].s, a[5].buttonKind, a[6].hasIcon ? &a[6].icon : nullptr);
    else if (n == "iconbutton") iconButton(ui, a[0].id, rect(1), a[5].icon, a[7].s, a[6].b);
    else if (n == "toggle") {
        const Id k = a[0].id;
        auto it = st.bools.find(k);
        if (it == st.bools.end()) it = st.bools.emplace(k, a[5].b).first;
        const bool on = it->second;
        if (toggle(ui, k, rect(1), on)) st.bools[k] = !on;
    }
    else if (n == "slider") {
        const Id k = a[0].id;
        auto it = st.doubles.find(k);
        if (it == st.doubles.end()) it = st.doubles.emplace(k, a[5].d).first;
        double v = it->second;
        slider(ui, k, rect(1), v, a[6].d, a[7].d, a[8].d, a[9].d, a[10].b);
        st.doubles[k] = v;
    }
    else if (n == "segmented" || n == "dropdown") {
        const Id k = a[0].id;
        auto it = st.ints.find(k);
        if (it == st.ints.end()) it = st.ints.emplace(k, a[5].i).first;
        int v = it->second;
        if (n == "segmented") segmented(ui, k, rect(1), a[6].list, v);
        else dropdown(ui, k, rect(1), a[6].list, v);
        st.ints[k] = v;
    }
    else if (n == "tabs") {
        const Id k = a[0].id;
        auto it = st.ints.find(k);
        if (it == st.ints.end()) it = st.ints.emplace(k, a[3].i).first;
        int v = it->second;
        tabs(ui, k, f(1), f(2), a[4].list, v);
        st.ints[k] = v;
    }
    else if (n == "textfield") {
        const Id k = a[0].id;
        auto it = st.strings.find(k);
        if (it == st.strings.end()) it = st.strings.emplace(k, a[9].s).first;
        std::string v = it->second;
        textField(ui, k, rect(1), v, a[8].s, a[5].icon, a[6].b, static_cast<std::size_t>(std::max(a[7].i, 0)));
        st.strings[k] = v;
    }
    else if (n == "keybind") {
        const Id k = a[0].id;
        auto it = st.ints.find(k);
        if (it == st.ints.end()) it = st.ints.emplace(k, a[5].i).first;
        int v = it->second;
        keybind(ui, k, rect(1), v);
        st.ints[k] = v;
    }
    else if (n == "info") infoIcon(ui, a[0].id, f(1), f(2), a[3].s);
    else if (n == "numberbox") {
        const Id k = a[0].id;
        auto it = st.doubles.find(k);
        if (it == st.doubles.end()) it = st.doubles.emplace(k, a[6].d).first;
        double v = it->second;
        numberBox(ui, k, a[1].id, rect(2), v, a[7].d, a[8].d, a[9].d, a[10].s, a[11].b);
        st.doubles[k] = v;
    }
    else if (n == "tooltip") ui.tooltip(a[0].id, rect(1), a[5].s);
    else if (n == "scroll") {
        const float off = beginScroll(ui, a[0].id, rect(1));
        ui.r.pushOffset(0.f, off);
    }
    else if (n == "endscroll") {
        ui.r.popOffset();
        endScroll(ui, a[0].id, rect(1), f(5));
    }
}

LRESULT CALLBACK galleryProc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) { return DefWindowProcA(hwnd, msg, wp, lp); }

std::string outputName(const std::string& base, int frame, bool many) {
    if (!many) return base;
    const std::size_t dot = base.rfind('.');
    if (dot == std::string::npos) return base + "." + std::to_string(frame);
    return base.substr(0, dot) + "." + std::to_string(frame) + base.substr(dot);
}

}  // namespace

int runGallery(const std::string& scenePath, int theme, double scale, const std::string& png, const std::string& raw,
               const PngWriter& writePng) {
    std::ifstream in(scenePath, std::ios::binary);
    if (!in) {
        std::fprintf(stderr, "%s: cannot read\n", scenePath.c_str());
        return 1;
    }
    std::stringstream ss;
    ss << in.rdbuf();
    std::string text = ss.str();
    text.erase(std::remove(text.begin(), text.end(), '\r'), text.end());
    Scene scene;
    std::string err;
    if (!parseScene(text, scene, err)) {
        std::fprintf(stderr, "%s: %s\n", scenePath.c_str(), err.c_str());
        return 1;
    }
    const int pw = static_cast<int>(std::lround(scene.w * scale));
    const int ph = static_cast<int>(std::lround(scene.h * scale));

    // A hidden window with the preview's pixel format, as vigil-preview makes it.
    WNDCLASSA wc{};
    wc.style = CS_OWNDC;
    wc.lpfnWndProc = galleryProc;
    wc.hInstance = GetModuleHandleA(nullptr);
    wc.lpszClassName = "VigilPreviewGallery";
    RegisterClassA(&wc);
    RECT r{0, 0, pw, ph};
    AdjustWindowRect(&r, WS_OVERLAPPEDWINDOW, FALSE);
    HWND hwnd = CreateWindowA("VigilPreviewGallery", "Vigil Preview (gallery)", WS_OVERLAPPEDWINDOW, CW_USEDEFAULT, CW_USEDEFAULT,
                              r.right - r.left, r.bottom - r.top, nullptr, nullptr, wc.hInstance, nullptr);
    HDC dc = GetDC(hwnd);
    PIXELFORMATDESCRIPTOR pfd{};
    pfd.nSize = sizeof(pfd);
    pfd.nVersion = 1;
    pfd.dwFlags = PFD_DRAW_TO_WINDOW | PFD_SUPPORT_OPENGL | PFD_DOUBLEBUFFER;
    pfd.iPixelType = PFD_TYPE_RGBA;
    pfd.cColorBits = 32;
    pfd.cDepthBits = 24;
    SetPixelFormat(dc, ChoosePixelFormat(dc, &pfd), &pfd);
    HGLRC rc = wglCreateContext(dc);
    if (!rc || !wglMakeCurrent(dc, rc)) {
        std::fprintf(stderr, "no OpenGL context\n");
        return 77;
    }
    glx::load();
    unsigned int colorTex = 0;
    const unsigned int fbo = glx::createFramebuffer(pw, ph, colorTex);
    if (!fbo) {
        std::fprintf(stderr, "no framebuffer objects\n");
        return 77;
    }
    std::vector<unsigned char> pixels;
    for (int y = 0; y < 8; ++y) {
        for (int x = 0; x < 8; ++x) {
            pixels.push_back(static_cast<unsigned char>(x * 32));
            pixels.push_back(static_cast<unsigned char>(y * 32));
            pixels.push_back(((x ^ y) & 1) ? 255 : 0);
            pixels.push_back(255);
        }
    }
    const unsigned int texture = glx::createTextureRGBA(8, 8, pixels.data());
    setTheme(theme, 0, CustomTheme{}, false);
    bool failed = false;
    {
        Ui ui;
        ui.fonts.initialize();
        const bool many = scene.captures.size() > 1;
        setMotionLevel(scene.motion);
        ui.focusRingAlways = scene.focusRing;
        State st;
        for (int fr = 0; fr < scene.frames; ++fr) {
            for (const Event& e : scene.events) {
                if (e.frame != fr) continue;
                switch (e.kind) {
                    case Ev::Mouse: ui.in.mx = e.x; ui.in.my = e.y; break;
                    case Ev::Press: ui.in.down[0] = true; ui.in.pressed[0] = true; break;
                    case Ev::Release: ui.in.down[0] = false; ui.in.released[0] = true; break;
                    case Ev::RPress: ui.in.pressed[1] = true; break;
                    case Ev::Wheel: ui.in.wheel += e.x; break;
                    case Ev::Key: ui.in.keys.push_back({e.i, true, e.ctrl, e.shift}); break;
                    case Ev::Char: ui.in.chars.push_back(static_cast<unsigned int>(e.i)); break;
                    case Ev::Tab: ui.moveFocus(1); break;
                    case Ev::BackTab: ui.moveFocus(-1); break;
                    case Ev::Theme: setTheme(e.i, 0, CustomTheme{}, false); break;
                    case Ev::Motion: setMotionLevel(e.x); break;
                }
            }
            const double now = scene.start + fr * scene.step;
            glClearColor(0.f, 0.f, 0.f, 1.f);
            glClear(GL_COLOR_BUFFER_BIT);
            tickTheme(now, motionLevel());
            ui.fonts.setScale(static_cast<float>(scale));
            ui.r.begin(pw, ph, static_cast<float>(scale), false);
            ui.beginFrame(now);
            for (const Call& c : scene.calls) call(ui, st, c, texture);
            ui.endFrame();
            ui.r.end();
            ui.fonts.collect();
            if (std::find(scene.captures.begin(), scene.captures.end(), fr) != scene.captures.end()) {
                glFinish();
                std::vector<unsigned char> px(static_cast<std::size_t>(pw) * ph * 4);
                glPixelStorei(GL_PACK_ALIGNMENT, 4);
                glReadPixels(0, 0, pw, ph, GL_RGBA, GL_UNSIGNED_BYTE, px.data());
                if (!raw.empty()) {
                    std::ofstream out(outputName(raw, fr, many), std::ios::binary | std::ios::trunc);
                    out.write(reinterpret_cast<const char*>(px.data()), static_cast<std::streamsize>(px.size()));
                    failed |= !out;
                }
                if (!png.empty()) failed |= !writePng(outputName(png, fr, many), pw, ph, px);
            }
        }
        ui.r.releaseResources();
        ui.fonts.releaseGraphics();
    }
    glx::deleteFramebuffer(fbo, colorTex);
    glDeleteTextures(1, &texture);
    wglMakeCurrent(nullptr, nullptr);
    wglDeleteContext(rc);
    ReleaseDC(hwnd, dc);
    DestroyWindow(hwnd);
    if (failed) {
        std::fprintf(stderr, "an output could not be written\n");
        return 1;
    }
    std::printf("rendered %s (%dx%d, theme %d, scale %g)\n", scenePath.c_str(), pw, ph, theme, scale);
    return 0;
}

}  // namespace vigil::preview
