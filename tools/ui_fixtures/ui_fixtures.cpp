// VigilUiFixtures — the C++ toolkit's side of the UI fixtures shared with Rust (P7B_PLAN.md V2, V4).
//
//   VigilUiFixtures generate <dir>   writes every fixture (deterministic) into <dir> (tests/fixtures/ui)
//   VigilUiFixtures check <dir>      regenerates them into memory and compares with the committed files
//                                    (exit 1 on any drift)
//
// crt.txt     the CRT math functions the toolkit calls (float and double), inputs and results as bits:
//             the Rust toolkit calls the same functions (vigil-ui tests/fixtures.rs recomputes every row)
// themes.txt  every built-in theme field by field, higher contrast, blends, Custom themes, hsv, accents
// highlight.txt  the world highlight's packed colors per theme and confidence (P7C-1, ABI 6)
// motion.txt  easing curves, the exponential approach, springs and tweens at every motion level
// sounds.txt  (frozen) the synthesized WAVs: length, FNV-1a 64 of the bytes, the header and first
//             samples. Generated here until P7C-1 removed the C++ interface sounds (src/ui/sound.cpp);
//             since then the committed file is the C++ reference and only the Rust side checks it.
//
// The Rust side (rust/crates/vigil-ui/tests/fixtures.rs) regenerates themes, sounds and motion as the
// same text and compares it with the committed files, and recomputes every crt.txt row; vigil-ffi's
// tests compare vigil_rs_theme_highlight with highlight.txt. This tool links the C++ toolkit that the
// launcher keeps until P8 (vigil_toolkit); VigilFormats links only the engine, so the UI's fixtures live
// here.

#include "../../src/ui/anim.h"
#include "../../src/ui/motion.h"
#include "../../src/ui/theme.h"

#include <algorithm>
#include <cinttypes>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <map>
#include <random>
#include <sstream>
#include <string>
#include <vector>

namespace fs = std::filesystem;
using namespace vigil::ui;

namespace {

std::string bits(float v) {
    std::uint32_t u;
    std::memcpy(&u, &v, 4);
    char b[16];
    std::snprintf(b, sizeof b, "%08" PRIx32, u);
    return b;
}

std::string bits(double v) {
    std::uint64_t u;
    std::memcpy(&u, &v, 8);
    char b[24];
    std::snprintf(b, sizeof b, "%016" PRIx64, u);
    return b;
}

// ── crt.txt ───────────────────────────────────────────────────────────────────────────────────
std::string crtTable() {
    std::mt19937_64 rng(7701);
    std::uniform_real_distribution<float> angle(-7.f, 7.f), unitF(0.f, 1.f), wide(-1000.f, 1000.f), expo(-60.f, 0.f),
        coord(-40.f, 40.f), px(-5000.f, 5000.f), pos(0.f, 1.0e6f), exps(0.f, 4.f);
    std::uniform_real_distribution<double> angleD(-7.0, 7.0), unitD(0.0, 1.0), expoD(-60.0, 0.0), coordD(-40.0, 40.0);
    std::string out = "# function<TAB>a<TAB>b<TAB>result (bits; float functions end in f; VigilUiFixtures generate)\n";
    auto f1 = [&](const char* fn, float a, float r) { out += std::string(fn) + "\t" + bits(a) + "\t" + bits(0.f) + "\t" + bits(r) + "\n"; };
    auto f2 = [&](const char* fn, float a, float b, float r) { out += std::string(fn) + "\t" + bits(a) + "\t" + bits(b) + "\t" + bits(r) + "\n"; };
    auto d1 = [&](const char* fn, double a, double r) { out += std::string(fn) + "\t" + bits(a) + "\t" + bits(0.0) + "\t" + bits(r) + "\n"; };
    auto d2 = [&](const char* fn, double a, double b, double r) { out += std::string(fn) + "\t" + bits(a) + "\t" + bits(b) + "\t" + bits(r) + "\n"; };

    // Angles: random, and the arc/corner subdivisions the renderer computes (i * 2π / n, start + i * sweep / n).
    std::vector<float> angles;
    for (int i = 0; i < 400; ++i) angles.push_back(angle(rng));
    for (int n : {4, 6, 8, 12, 16, 24, 32, 48, 64}) {
        for (int i = 0; i <= n; ++i) {
            angles.push_back(static_cast<float>(i) / static_cast<float>(n) * 6.2831853f);
            angles.push_back(-1.5707963f + 3.14159265f * 0.5f * static_cast<float>(i) / static_cast<float>(n));
        }
    }
    for (float a : angles) { f1("sinf", a, std::sin(a)); f1("cosf", a, std::cos(a)); }
    for (int i = 0; i < 150; ++i) { const float a = angle(rng) * 0.21f; f1("tanf", a, std::tan(a)); }
    for (int i = 0; i <= 100; ++i) { const float a = -1.f + 0.02f * static_cast<float>(i); f1("acosf", a, std::acos(a)); }
    for (int i = 0; i < 200; ++i) { const float y = coord(rng), x = coord(rng); f2("atan2f", y, x, std::atan2(y, x)); }
    // pow: the glyph gamma on every coverage level, easing (2^-10t, (2 - 2t)^3), 10^decimals, random.
    for (int c = 0; c < 256; ++c) { const float a = static_cast<float>(c) / 255.f; f2("powf", a, 0.85f, std::pow(a, 0.85f)); }
    for (int i = 0; i <= 100; ++i) {
        const float t = static_cast<float>(i) / 100.f;
        f2("powf", 2.f, -10.f * t, std::pow(2.f, -10.f * t));
        f2("powf", -2.f * t + 2.f, 3.f, std::pow(-2.f * t + 2.f, 3.f));
    }
    for (int k = -2; k <= 6; ++k) f2("powf", 10.f, static_cast<float>(k), std::pow(10.f, static_cast<float>(k)));
    for (int i = 0; i < 300; ++i) { const float b = unitF(rng) * 2.f, e = exps(rng); f2("powf", b, e, std::pow(b, e)); }
    for (int i = 0; i < 300; ++i) { const float a = expo(rng); f1("expf", a, std::exp(a)); }
    for (int i = 0; i < 200; ++i) { const float a = pos(rng) * (i % 2 ? 1.f : 1e-4f); f1("sqrtf", a, std::sqrt(a)); }
    for (int i = 0; i < 300; ++i) {
        const float a = wide(rng);
        const float b = i % 4 == 0 ? 360.f : i % 4 == 1 ? 1.f : i % 4 == 2 ? 0.9f : 6.2831853f;
        f2("fmodf", a, b, std::fmod(a, b));
    }
    for (int i = 0; i < 200; ++i) {
        const float a = i % 3 == 0 ? std::floor(px(rng)) + 0.5f : px(rng);
        f1("floorf", a, std::floor(a));
        f1("ceilf", a, std::ceil(a));
        f1("roundf", a, std::round(a));
        out += "lroundf\t" + bits(a) + "\t" + bits(0.f) + "\t" + std::to_string(std::lround(a)) + "\n";
    }
    // Double: the sounds (sin, exp of double arguments), tweens, icon geometry.
    for (int i = 0; i < 300; ++i) { const double a = angleD(rng) * 200.0; d1("sin", a, std::sin(a)); d1("cos", a, std::cos(a)); }
    for (int i = 0; i < 200; ++i) { const double a = expoD(rng); d1("exp", a, std::exp(a)); }
    for (int i = 0; i < 100; ++i) { const double a = angleD(rng) * 0.21; d1("tan", a, std::tan(a)); }
    for (int i = 0; i <= 100; ++i) { const double a = -1.0 + 0.02 * i; d1("acos", a, std::acos(a)); }
    for (int i = 0; i < 100; ++i) { const double y = coordD(rng), x = coordD(rng); d2("atan2", y, x, std::atan2(y, x)); }
    for (int i = 0; i < 200; ++i) { const double b = unitD(rng) * 2.0, e = unitD(rng) * 4.0; d2("pow", b, e, std::pow(b, e)); }
    for (int i = 0; i < 100; ++i) { const double a = coordD(rng) * 100.0; d2("fmod", a, 360.0, std::fmod(a, 360.0)); }
    for (int i = 0; i < 100; ++i) { const double a = unitD(rng) * 1e6; d1("sqrt", a, std::sqrt(a)); }
    return out;
}

// ── themes.txt ────────────────────────────────────────────────────────────────────────────────
void color(std::string& out, const char* name, const Color& c) {
    out += std::string(name) + " " + bits(c.r) + " " + bits(c.g) + " " + bits(c.b) + " " + bits(c.a) + "\n";
}

void dumpTheme(std::string& out, const char* label, const Theme& t) {
    out += std::string("theme ") + label + " \"" + t.name + "\" \"" + t.description + "\" light " + (t.light ? "1" : "0") + "\n";
    color(out, "backdropTint", t.backdropTint);
    color(out, "windowTop", t.windowTop);
    color(out, "windowBottom", t.windowBottom);
    color(out, "rail", t.rail);
    color(out, "surface", t.surface);
    color(out, "surfaceRaised", t.surfaceRaised);
    color(out, "surfaceHover", t.surfaceHover);
    color(out, "inset", t.inset);
    color(out, "border", t.border);
    color(out, "borderStrong", t.borderStrong);
    color(out, "divider", t.divider);
    color(out, "highlight", t.highlight);
    color(out, "text", t.text);
    color(out, "textMuted", t.textMuted);
    color(out, "textFaint", t.textFaint);
    color(out, "textOnAccent", t.textOnAccent);
    color(out, "accent", t.accent);
    color(out, "sevClear", t.sevClear);
    color(out, "sevNotice", t.sevNotice);
    color(out, "sevAlert", t.sevAlert);
    color(out, "sevCritical", t.sevCritical);
    color(out, "verdict", t.verdict);
    for (int i = 0; i < 6; ++i) color(out, ("chart" + std::to_string(i)).c_str(), t.chart[i]);
    color(out, "accentSoft", t.accentSoft());
    out += "floats " + bits(t.backdropBlur) + " " + bits(t.radiusWindow) + " " + bits(t.radiusCard) + " " + bits(t.radiusControl) +
           " " + bits(t.shadowStrength) + " " + bits(t.glow) + "\n";
    for (float c : {-5.f, 0.f, 7.5f, 14.99f, 15.f, 22.2f, 39.9f, 40.f, 52.f, 64.9f, 65.f, 75.f, 84.99f, 85.f, 92.5f, 100.f, 120.f})
        color(out, ("sev:" + bits(c)).c_str(), t.severity(c));
}

std::string themesTable() {
    std::string out = "# Built-in themes, higher contrast, blends, Custom themes, hsv, accents (bits; VigilUiFixtures generate)\n";
    const auto& all = themes();
    out += "count " + std::to_string(all.size()) + "\n";
    for (std::size_t i = 0; i < all.size(); ++i) dumpTheme(out, ("builtin:" + std::to_string(i)).c_str(), all[i]);
    for (std::size_t i = 0; i < all.size(); ++i) dumpTheme(out, ("contrast:" + std::to_string(i)).c_str(), withHigherContrast(all[i]));
    for (std::size_t i = 0; i < all.size(); ++i) {
        for (float t : {-0.2f, 0.f, 0.37f, 0.5f, 0.92f, 1.f}) {
            const std::size_t j = (i + 1) % all.size();
            dumpTheme(out, ("blend:" + std::to_string(i) + ":" + std::to_string(j) + ":" + bits(t)).c_str(), blendThemes(all[i], all[j], t));
        }
    }
    const float hues[] = {-30.f, 0.f, 59.99f, 151.f, 228.f, 359.5f, 725.f};
    const float tints[] = {0.f, 0.3f, 1.2f};
    const float contrasts[] = {0.7f, 0.9f, 1.f, 1.25f, 1.6f};
    const float radii[] = {0.4f, 1.f, 1.3f};
    const float glows[] = {-0.1f, 0.5f, 1.2f};
    for (int k = 0; k < 24; ++k) {
        CustomTheme c;
        c.base = k % 11 - 1;  // -1 and 9 exercise the clamp
        c.hue = hues[k % 7];
        c.tint = tints[k % 3];
        c.contrast = contrasts[k % 5];
        c.radius = radii[(k / 3) % 3];
        c.glow = glows[(k / 2) % 3];
        dumpTheme(out, ("custom:" + std::to_string(c.base) + ":" + bits(c.hue) + ":" + bits(c.tint) + ":" + bits(c.contrast) + ":" +
                        bits(c.radius) + ":" + bits(c.glow)).c_str(),
                  deriveCustomTheme(c));
    }
    for (float h : {-725.f, -30.f, 0.f, 30.f, 59.99f, 60.f, 119.5f, 180.f, 228.f, 300.f, 359.99f, 360.f, 725.f})
        for (float s : {0.f, 0.48f, 1.f})
            for (float v : {0.08f, 1.f}) color(out, ("hsv:" + bits(h) + ":" + bits(s) + ":" + bits(v)).c_str(), hsv(h, s, v));
    for (const auto& a : accentChoices()) color(out, (std::string("accent:") + a.first).c_str(), a.second);
    return out;
}

// ── highlight.txt ─────────────────────────────────────────────────────────────────────────────
// The world highlight's colors as the runtime packed them from the C++ theme until P7C-1 (runtime.cpp
// rgbOf: each channel (int)(c * 255 + 0.5)); since ABI 6 vigil_rs_theme_highlight packs them from the
// Rust theme (rust/crates/vigil-ffi/tests/ffi.rs compares every row).
std::string highlightTable() {
    auto rgbOf = [](const Color& c) {
        char b[8];
        std::snprintf(b, sizeof b, "%06x", (static_cast<int>(c.r * 255.f + 0.5f) << 16) | (static_cast<int>(c.g * 255.f + 0.5f) << 8) |
                                               static_cast<int>(c.b * 255.f + 0.5f));
        return std::string(b);
    };
    std::string out = "# theme confidence(bits) severity-rgb verdict-rgb (VigilUiFixtures generate)\n";
    auto rows = [&](const std::string& label, const Theme& t) {
        for (int i = -4; i <= 204; ++i) {
            const float c = static_cast<float>(i) * 0.5f + (i % 3 == 0 ? 0.013f : 0.f);
            out += "highlight " + label + " " + bits(c) + " " + rgbOf(t.severity(c)) + " " + rgbOf(t.verdict) + "\n";
        }
    };
    const auto& all = themes();
    for (std::size_t i = 0; i < all.size(); ++i) rows("builtin:" + std::to_string(i), all[i]);
    for (int k = 0; k < 4; ++k) {
        CustomTheme c;
        c.base = k * 2;
        c.hue = 40.f + 90.f * static_cast<float>(k);
        c.tint = 0.25f * static_cast<float>(k);
        rows("custom:" + std::to_string(c.base) + ":" + bits(c.hue) + ":" + bits(c.tint), deriveCustomTheme(c));
    }
    return out;
}

// ── motion.txt ────────────────────────────────────────────────────────────────────────────────
std::string motionTable() {
    std::string out = "# easing, approach, springs and tweens at motion levels 1, 0.35, 0 (bits; VigilUiFixtures generate)\n";
    for (int i = -10; i <= 30; ++i) {
        const float t = static_cast<float>(i) * 0.05f;
        out += "ease " + bits(t) + " " + bits(ease::clamp01(t)) + " " + bits(ease::outCubic(t)) + " " + bits(ease::inOutCubic(t)) + " " +
               bits(ease::outExpo(t)) + " " + bits(ease::outQuint(t)) + " " + bits(ease::outBack(t)) + " " + bits(ease::outBack(t, 2.1f)) +
               " " + bits(ease::emphasized(t)) + "\n";
    }
    const motion::SpringSpec specs[] = {motion::kPress, motion::kToggle, motion::kIndicator, motion::kGrow,
                                        motion::kScroll, motion::kToast, motion::kReflow};
    for (float m : {1.f, 0.35f, 0.f}) {
        setMotionLevel(m);
        out += "motion " + bits(m) + " " + bits(motionLevel()) + "\n";
        for (float rate : {motion::kHover, motion::kSelect, motion::kReveal, motion::kFade, motion::kValue, motion::kChart}) {
            float x = 0.f;
            std::string line = "approach " + bits(rate);
            for (int f = 0; f < 40; ++f) {
                x = approach(x, f < 25 ? 1.f : -0.5f, rate, f % 7 == 3 ? 0.05f : 1.f / 60.f);
                line += " " + bits(x);
            }
            out += line + "\n";
        }
        for (const auto& sp : specs) {
            for (float dt : {1.f / 60.f, 1.f / 144.f, 1.f / 24.f, 0.25f}) {
                Spring s;
                std::string line = "spring " + bits(sp.stiffness) + " " + bits(sp.damping) + " " + bits(dt);
                for (int f = 0; f < 90; ++f) {
                    const float target = f < 45 ? 1.f : f < 70 ? -0.3f : 0.6f;
                    if (f == 0) s.snap(0.f);
                    s.step(target, dt, sp.stiffness, sp.damping);
                    line += " " + bits(s.x) + ":" + bits(s.v);
                }
                out += line + "\n";
            }
        }
        std::string tw = "tween";
        for (int i = -2; i <= 40; ++i) {
            const double now = 100.0 + i * (1.0 / 60.0);
            tw += " " + bits(motion::progress(now, 100.0, motion::kMenuOpen)) + ":" + bits(motion::progress(now, 100.0, 0.f)) + ":" +
                  bits(motion::stagger(now, 100.0, i % 11 - 1)) + ":" + bits(motion::pulse(now, 100.0)) + ":" +
                  bits(motion::travel(motion::kPageTravel));
        }
        out += tw + "\n";
    }
    setMotionLevel(1.f);
    return out;
}

std::map<std::string, std::string> generated() {
    return {{"crt.txt", crtTable()}, {"themes.txt", themesTable()}, {"highlight.txt", highlightTable()}, {"motion.txt", motionTable()}};
}

bool readFile(const fs::path& p, std::string& out) {
    std::ifstream in(p, std::ios::binary);
    if (!in) return false;
    std::ostringstream ss;
    ss << in.rdbuf();
    out = ss.str();
    out.erase(std::remove(out.begin(), out.end(), '\r'), out.end());
    return true;
}

}  // namespace

int main(int argc, char** argv) {
    if (argc != 3) {
        std::printf("usage: VigilUiFixtures generate|check <dir>\n");
        return 2;
    }
    const std::string cmd = argv[1];
    const fs::path dir = argv[2];
    const auto files = generated();
    if (cmd == "generate") {
        for (const auto& kv : files) {
            std::ofstream out(dir / kv.first, std::ios::binary | std::ios::trunc);
            out << kv.second;
            if (!out) { std::printf("cannot write %s\n", kv.first.c_str()); return 2; }
        }
        std::printf("wrote %zu files under %s\n", files.size(), dir.string().c_str());
        return 0;
    }
    if (cmd == "check") {
        int problems = 0;
        for (const auto& kv : files) {
            std::string committed;
            if (!readFile(dir / kv.first, committed)) { std::printf("  MISSING %s\n", kv.first.c_str()); ++problems; }
            else if (committed != kv.second) { std::printf("  DRIFT   %s (regenerate: VigilUiFixtures generate)\n", kv.first.c_str()); ++problems; }
        }
        std::printf("%zu UI fixtures: %s\n", files.size(), problems ? "DIFFERENCES" : "all match the committed fixtures");
        return problems ? 1 : 0;
    }
    std::printf("usage: VigilUiFixtures generate|check <dir>\n");
    return 2;
}
