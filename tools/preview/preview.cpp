// Vigil UI preview — runs the real UI and detection engine outside Minecraft.
//
// A small simulated arena (legitimate players and players running specific cheats) feeds the
// engine with WorldFrames, exactly like the game adapter, so every screen shows real evidence. The
// engine is the Rust engine behind the engine host, as in Vigil.dll (RUST_PLAN.md P5).
//
//   VigilPreview.exe                       interactive window
//   VigilPreview.exe --shot out.png [--page evidence] [--theme 0..4] [--size 1600x1000]
//                    [--mouse x,y] [--hud] [--check bhop] [--accent N] [--frames N]

#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#include <GL/gl.h>

#include "../../src/core/log.h"
#include "../../src/core/settings.h"
#include "../../src/detection/config_binding.h"
#include "../../src/detection/engine.h"
#include "../../src/identity/identity.h"
#include "../../src/shadow/host.h"
#include "../../src/shadow/services_driver.h"
#include "../../src/shadow/ui_driver.h"
#include "../../src/shadow/vigil_rs.h"
#include "../../src/ui/sound.h"
#include "gallery.h"
#include "../../src/ui/app.h"
#include "../../src/ui/gfx.h"
#include "../../src/ui/pages.h"
#include "../../src/ui/records.h"
#include "../../src/ui/sound.h"
#include "../../src/utilities/utilities.h"

#include <algorithm>
#include <cmath>
#include <unordered_map>
#include <cstdio>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <random>
#include <sstream>
#include <string>
#include <vector>

namespace vigil::ui {
void setPreviewMode(bool preview);
}

using namespace vigil;
using namespace vigil::detection;

namespace {

// A host action the workflows compare (report, folders, new session, trace): RUST_PLAN.md P7C.
std::vector<std::string> g_actions;

// ── Simulated arena ──────────────────────────────────────────────────────────────────────────

struct Sim {
    PlayerFrame f;
    Vec3 motion;
    double moveYaw = 0.0;
    int swingTicks = -1;
    Sim(int id, const char* name, double x, double z) {
        f.entityId = id;
        f.name = name;
        char uuid[64];
        std::snprintf(uuid, sizeof(uuid), "5f1c%04x-7a2b-4c3d-9e8f-%012d", id, id * 7919);
        f.uuid = uuid;
        f.pos = {x, 64.0, z};
        f.onGround = true;
        f.serverPosition = true;
        f.potionsKnown = true;
        f.blockBelow = 2;
        f.blockAboveHead = 0;
        f.heldItem = 276;
        f.health = 20.f;
    }
    void anim() {
        if (swingTicks >= 0 && ++swingTicks >= 6) { swingTicks = -1; f.swingInProgress = false; f.swingProgress = 0; }
        else if (swingTicks >= 0) f.swingProgress = swingTicks;
        if (f.hurtTime > 0) --f.hurtTime;
    }
    void swing() { swingTicks = 0; f.swingInProgress = true; f.swingProgress = 0; }
    void hurt() { f.hurtTime = 10; }
    void lookAt(const Sim& o) {
        const Vec3 eye{f.pos.x, f.pos.y + 1.62, f.pos.z};
        const Vec3 c{o.f.pos.x, o.f.pos.y + 0.9, o.f.pos.z};
        f.yaw = static_cast<float>(yawTowards(eye, c));
        f.pitch = static_cast<float>(pitchTowards(eye, c));
    }
    void physics(double input, bool jump, double speedOverride = 0.0) {
        const double rad = moveYaw * 3.14159265358979323846 / 180.0;
        const Vec3 fwd{-std::sin(rad), 0.0, std::cos(rad)};
        f.sprinting = input > 0;
        if (speedOverride > 0.0) {
            f.pos = f.pos + fwd * speedOverride;
            if (f.onGround && jump) { motion.y = 0.25; f.onGround = false; f.pos.y += 0.01; }
        } else if (f.onGround) {
            if (jump) { motion.y = 0.42; if (f.sprinting) motion = motion + fwd * 0.2; }
            motion = motion + fwd * (0.13 * input);
            f.pos = f.pos + Vec3{motion.x, 0.0, motion.z};
            motion.x *= 0.546;
            motion.z *= 0.546;
        } else {
            motion = motion + fwd * (0.026 * input);
            f.pos = f.pos + Vec3{motion.x, 0.0, motion.z};
            motion.x *= 0.91;
            motion.z *= 0.91;
        }
        f.pos.y += motion.y;
        if (f.pos.y <= 64.0) { f.pos.y = 64.0; motion.y = 0.0; f.onGround = true; }
        else { f.onGround = false; motion.y = (motion.y - 0.08) * 0.98; }
    }
    PlayerFrame frame() const {
        PlayerFrame o = f;
        o.pos.x = std::round(f.pos.x * 32.0) / 32.0;
        o.pos.y = std::round(f.pos.y * 32.0) / 32.0;
        o.pos.z = std::round(f.pos.z * 32.0) / 32.0;
        o.yaw = static_cast<float>(std::round(f.yaw / 1.40625) * 1.40625);
        o.pitch = static_cast<float>(std::round(f.pitch / 1.40625) * 1.40625);
        return o;
    }
};

class Arena {
public:
    Arena() {
        add(1, "You", 5, -10).f.isLocal = true;
        add(2, "Brightwater", 0, 0);
        add(3, "tidewalker", 0, 2.6);
        add(4, "Kestrel", 20, 0);
        add(5, "Nimbus", 17.8, 0.6);
        add(6, "Vale", 22.2, 0.6);
        add(7, "Morrow", 0, 20);
        add(8, "Fennick", 0, 24.3);
        add(9, "Lowhop_", 40, 40);
        add(10, "Quill", -20, 0);
        add(11, "Sorrel", -20, 3);
        add(12, "Harrow", -20, 17.4);
        add(13, "Ashen", -20, 20);
        add(14, "Wren", 60, -30);
        // A nicked player: Hypixel nicks carry version-1 UUIDs.
        add(15, "Disguised", 64, -26).f.uuid = "0b4f2ba3-6c5d-1e8f-9a0b-1c2d3e4f5a6b";
        // A shopkeeper NPC (version-2 UUID): filtered, never listed or analyzed.
        add(16, "Item_Shop", 70, -20).f.uuid = "3c4d5e6f-1a2b-2c3d-8e9f-0a1b2c3d4e5f";
        // Players from the previous game (present only before the world change).
        earlier_.emplace_back(31, "Ember", 30, 60);
        earlier_.emplace_back(32, "Thistle", 34, 60);
        earlier_.emplace_back(33, "Corvid", 38, 60);
    }

    static std::string uuidOf(int id) {
        char uuid[64];
        std::snprintf(uuid, sizeof(uuid), "5f1c%04x-7a2b-4c3d-9e8f-%012d", id, id * 7919);
        return uuid;
    }
    bool previousGame = false;

    void step(Tick tick) {
        Sim& you = get("You");
        (void)you;
        const int t = static_cast<int>(tick % 100000);
        // Legit duel: alternate hits, real knockback.
        duel(get("Brightwater"), get("tidewalker"), t, 2.6, true, false);
        // Multi-target aura.
        {
            Sim& a = get("Kestrel");
            Sim& v1 = get("Nimbus");
            Sim& v2 = get("Vale");
            a.lookAt((t / 6) % 2 ? v1 : v2);
            if (t % 12 == 0) {
                v1.f.pos = {17.8, 64.0, 0.6};
                v2.f.pos = {22.2, 64.0, 0.6};
                v1.motion = v2.motion = {};
                v1.f.onGround = v2.f.onGround = true;
            }
            if (t % 12 == 0 && phase(t, 3)) a.swing();
            if (t % 12 == 1 && phase(t, 3)) {
                for (Sim* v : {&v1, &v2}) {
                    v->hurt();
                    const Vec3 away = (v->f.pos - a.f.pos).horizontal();
                    const double len = std::max(1e-6, away.horizontalLength());
                    v->motion = away * (0.4 / len);
                    v->motion.y = 0.3608;
                    v->f.onGround = false;
                    v->f.pos.y += 0.0001;
                }
            }
            for (Sim* v : {&v1, &v2}) {
                if (!v->f.onGround) {
                    v->f.pos = v->f.pos + v->motion;
                    v->motion.x *= 0.91;
                    v->motion.z *= 0.91;
                    if (v->f.pos.y <= 64.0) { v->f.pos.y = 64.0; v->motion = {}; v->f.onGround = true; }
                    else v->motion.y = (v->motion.y - 0.08) * 0.98;
                }
                v->f.pos.x += (t % 2 == 0 ? 0.03 : -0.03);
            }
        }
        // Reach.
        duel(get("Morrow"), get("Fennick"), t, 4.3, phase(t, 2), false);
        // Low-hop speed.
        {
            Sim& b = get("Lowhop_");
            b.moveYaw += 0.6;
            if (phase(t, 4)) b.physics(1.0, true, 0.55);
            else b.physics(1.0, true);
        }
        // Autoclicker.
        {
            Sim& q = get("Quill");
            q.lookAt(get("Sorrel"));
            if (phase(t, 5) ? t % 4 == 0 : rng_() % 5 == 0) q.swing();
        }
        // Anti-knockback victim.
        duel(get("Harrow"), get("Ashen"), t, 2.6, true, phase(t, 6));
        // Wanderer.
        {
            Sim& w = get("Wren");
            w.moveYaw += 2.0;
            w.physics(1.0, (t % 30) < 15);
        }
        for (Sim& s : sims_) {
            if (s.f.name != "Lowhop_" && s.f.name != "Wren") s.f.sprinting = false;
            s.anim();
        }
        // Relay floor sample (some player swinging at the server's cadence).
        if (t < 60 && t % 3 == 0) get("Wren").swing();
    }

    WorldFrame frame(Tick tick, double timeMs) {
        WorldFrame w;
        w.tick = tick;
        w.timeMs = timeMs;
        w.context = GameContext::InGame;
        w.contextDetail = "BED WARS";
        for (const Sim& s : sims_) w.players.push_back(s.frame());
        if (previousGame) {
            for (Sim& s : earlier_) {
                s.moveYaw += 1.0;
                s.physics(0.6, false);
                w.players.push_back(s.frame());
            }
        }
        w.worldChanged = worldChangePending_;
        worldChangePending_ = false;
        return w;
    }
    void endPreviousGame() {
        previousGame = false;
        worldChangePending_ = true;
    }

private:
    // Cheaters act in bursts so confidence rises and decays visibly.
    static bool phase(int t, int seed) { return ((t / 400) + seed) % 3 != 0; }

    Sim& add(int id, const char* name, double x, double z) {
        sims_.emplace_back(id, name, x, z);
        return sims_.back();
    }
    Sim& get(const char* name) {
        for (Sim& s : sims_) if (s.f.name == name) return s;
        return sims_.front();
    }
    void duel(Sim& a, Sim& v, int t, double dist, bool active, bool antiKb) {
        const int k = t % 12;
        if (k == 0) {
            v.f.pos = {a.f.pos.x + 0.03 * std::sin(t * 0.1), 64.0, a.f.pos.z + dist};
            v.f.onGround = true;
            v.motion = {};
        }
        a.lookAt(v);
        if (!active) return;
        if (k == 0) a.swing();
        if (k == 1) {
            v.hurt();
            if (!antiKb) { v.motion.y = 0.3608; v.motion.z += 0.4; v.f.onGround = false; v.f.pos.y += 0.0001; }
        }
        if (!v.f.onGround || v.motion.horizontalLength() > 0) {
            v.f.pos = v.f.pos + v.motion;
            v.motion.x *= v.f.onGround ? 0.546 : 0.91;
            v.motion.z *= v.f.onGround ? 0.546 : 0.91;
            if (v.f.pos.y <= 64.0) { v.f.pos.y = 64.0; v.motion.y = 0; v.f.onGround = true; }
            else { v.f.onGround = false; v.motion.y = (v.motion.y - 0.08) * 0.98; }
        }
        v.f.pos.x += (k % 2 == 0 ? 0.04 : -0.04);
    }

    std::vector<Sim> sims_;
    std::vector<Sim> earlier_;
    bool worldChangePending_ = false;
    std::mt19937 rng_{42};
};

// ── Host ─────────────────────────────────────────────────────────────────────────────────────

// Deterministic pixel-art faces (8×8, Minecraft skin layout) so the preview shows real avatars.
unsigned int makeFaceTexture(const std::string& name) {
    std::uint32_t h = 2166136261u;
    for (char c : name) { h ^= static_cast<unsigned char>(c); h *= 16777619u; }
    auto pick = [&](int shift, int n) { return static_cast<int>((h >> shift) % static_cast<std::uint32_t>(n)); };
    static const unsigned char skins[5][3] = {{236, 188, 156}, {214, 160, 120}, {170, 120, 84}, {120, 82, 58}, {246, 210, 182}};
    static const unsigned char hairs[6][3] = {{40, 28, 20}, {92, 60, 36}, {196, 152, 82}, {20, 20, 24}, {150, 62, 40}, {210, 210, 200}};
    static const unsigned char eyes[4][3] = {{60, 90, 160}, {60, 120, 70}, {90, 60, 40}, {40, 40, 40}};
    const auto* sk = skins[pick(0, 5)];
    const auto* hr = hairs[pick(3, 6)];
    const auto* ey = eyes[pick(7, 4)];
    const int fringe = 1 + pick(10, 2);
    std::vector<unsigned char> px(64 * 64 * 4, 0);
    auto put = [&](int x, int y, const unsigned char* c, unsigned char a = 255) {
        unsigned char* p = &px[static_cast<std::size_t>((y * 64 + x) * 4)];
        p[0] = c[0]; p[1] = c[1]; p[2] = c[2]; p[3] = a;
    };
    for (int y = 0; y < 8; ++y) {
        for (int x = 0; x < 8; ++x) {
            const bool hair = y < fringe || ((x == 0 || x == 7) && y < 4);
            unsigned char c[3] = {sk[0], sk[1], sk[2]};
            if (hair) { c[0] = hr[0]; c[1] = hr[1]; c[2] = hr[2]; }
            const int shade = ((x * 7 + y * 3 + static_cast<int>(h)) % 5) - 2;
            for (unsigned char& v : c) v = static_cast<unsigned char>(std::clamp(v + shade * 4, 0, 255));
            put(8 + x, 8 + y, c);
        }
    }
    const unsigned char white[3] = {240, 240, 240};
    put(9, 12, white); put(10, 12, ey); put(13, 12, ey); put(14, 12, white);
    const unsigned char mouth[3] = {static_cast<unsigned char>(sk[0] * 0.6), static_cast<unsigned char>(sk[1] * 0.45), static_cast<unsigned char>(sk[2] * 0.45)};
    put(11, 14, mouth); put(12, 14, mouth);
    return ui::glx::createTextureRGBA(64, 64, px.data());
}

class PreviewHost final : public ui::Host {
public:
    detection::Engine* engine = nullptr;
    void reportPlayer(const std::string& name) override {
        std::printf("[preview] report %s\n", name.c_str());
        g_actions.push_back("report " + name);
    }
    void openFolder(const std::string& path) override {
        std::printf("[preview] open %s\n", path.c_str());
        g_actions.push_back("open " + std::filesystem::path(path).filename().string());
    }
    std::string dataDirectory() const override { return "C:\\Users\\you\\AppData\\Local\\Vigil"; }
    bool connectedToHypixel() const override { return true; }
    std::string signalSummary() const override { return "All signals available (simulated arena)"; }
    void newSession() override { g_actions.push_back("new session"); }
    bool setTraceRecording(bool on) override {
        g_actions.push_back(on ? "trace on" : "trace off");
        return false;
    }
    ui::RuntimeStatus runtimeStatus() const override {
        ui::RuntimeStatus s;
        s.hosted = false;
        s.hypixel = true;
        s.server = "mc.hypixel.net";
        s.samplerResolved = true;
        for (const char* n : {"Server positions", "Head rotation", "Movement attribute", "Potion effects", "Block probes", "Held items",
                              "Arm swings", "Hurt animations", "Player list", "Player latency"}) {
            s.signals.push_back({n, true, ""});
        }
        s.dataDir = dataDirectory();
        return s;
    }
    bool playerFace(const std::string& key, ui::FaceTexture& out) override {
        if (!engine) return false;
        const auto* r = engine->session().find(key);
        if (!r) return false;
        auto it = faces_.find(key);
        if (it == faces_.end()) it = faces_.emplace(key, makeFaceTexture(r->name)).first;
        out.texture = it->second;
        return true;
    }

private:
    std::unordered_map<std::string, unsigned int> faces_;
};

double qpcMs() {
    static LARGE_INTEGER f = [] { LARGE_INTEGER x; QueryPerformanceFrequency(&x); return x; }();
    LARGE_INTEGER t;
    QueryPerformanceCounter(&t);
    return static_cast<double>(t.QuadPart) * 1000.0 / static_cast<double>(f.QuadPart);
}

// Procedural "game world" behind the UI so the backdrop blur has something to work with.
// The world leaves a band between the sky and the terrain unpainted, which keeps the previous frame.
// When two interfaces draw one frame in turn (--ui compare), the band is cleared, so that neither sees
// the other's frame through its backdrop.
bool g_clearWorld = false;
std::string g_recordsDir;   // the scratch records folder (script action "place")

void drawWorld(int w, int h, double tSec) {
    glViewport(0, 0, w, h);
    if (g_clearWorld) {
        glClearColor(0.f, 0.f, 0.f, 1.f);
        glClear(GL_COLOR_BUFFER_BIT);
    }
    glMatrixMode(GL_PROJECTION);
    glLoadIdentity();
    glOrtho(0, w, h, 0, -1, 1);
    glMatrixMode(GL_MODELVIEW);
    glLoadIdentity();
    glDisable(GL_TEXTURE_2D);
    glDisable(GL_BLEND);
    glBegin(GL_QUADS);
    glColor3f(0.42f, 0.62f, 0.92f);
    glVertex2f(0, 0);
    glVertex2f(static_cast<float>(w), 0);
    glColor3f(0.75f, 0.86f, 0.98f);
    glVertex2f(static_cast<float>(w), h * 0.62f);
    glVertex2f(0, h * 0.62f);
    glEnd();
    // Sun.
    glColor3f(1.f, 0.96f, 0.82f);
    glBegin(GL_QUADS);
    const float sx = w * 0.72f, sy = h * 0.18f, ss = h * 0.06f;
    glVertex2f(sx - ss, sy - ss); glVertex2f(sx + ss, sy - ss); glVertex2f(sx + ss, sy + ss); glVertex2f(sx - ss, sy + ss);
    glEnd();
    // Blocky terrain.
    const int cols = 48;
    const float bw = static_cast<float>(w) / cols;
    for (int i = 0; i < cols; ++i) {
        const float hh = h * (0.22f + 0.08f * std::sin(i * 0.45f) + 0.05f * std::sin(i * 1.7f + 1.3f));
        const float top = std::floor((h - hh) / bw) * bw;
        glColor3f(0.36f, 0.62f, 0.25f);
        glBegin(GL_QUADS);
        glVertex2f(i * bw, top); glVertex2f((i + 1) * bw, top); glVertex2f((i + 1) * bw, top + bw); glVertex2f(i * bw, top + bw);
        glEnd();
        glColor3f(0.48f, 0.34f, 0.22f);
        glBegin(GL_QUADS);
        glVertex2f(i * bw, top + bw); glVertex2f((i + 1) * bw, top + bw); glVertex2f((i + 1) * bw, static_cast<float>(h));
        glVertex2f(i * bw, static_cast<float>(h));
        glEnd();
    }
    // A few "players".
    for (int i = 0; i < 4; ++i) {
        const float px = w * (0.2f + 0.18f * i) + 20.f * static_cast<float>(std::sin(tSec + i));
        const float py = h * 0.58f;
        glColor3f(0.2f + 0.15f * i, 0.25f, 0.55f - 0.1f * i);
        glBegin(GL_QUADS);
        glVertex2f(px, py); glVertex2f(px + 18, py); glVertex2f(px + 18, py + 54); glVertex2f(px, py + 54);
        glEnd();
    }
}

// Minimal PNG writer (stored deflate blocks).
std::uint32_t crc32(const unsigned char* d, std::size_t n, std::uint32_t c = 0xFFFFFFFFu) {
    static std::uint32_t table[256];
    static bool init = false;
    if (!init) {
        for (std::uint32_t i = 0; i < 256; ++i) {
            std::uint32_t k = i;
            for (int j = 0; j < 8; ++j) k = (k & 1) ? 0xEDB88320u ^ (k >> 1) : k >> 1;
            table[i] = k;
        }
        init = true;
    }
    for (std::size_t i = 0; i < n; ++i) c = table[(c ^ d[i]) & 0xFF] ^ (c >> 8);
    return c;
}

bool writePng(const std::string& path, int w, int h, const std::vector<unsigned char>& rgba) {
    std::vector<unsigned char> raw;
    raw.reserve(static_cast<std::size_t>((w * 3 + 1) * h));
    for (int y = h - 1; y >= 0; --y) {  // GL rows are bottom-up
        raw.push_back(0);
        for (int x = 0; x < w; ++x) {
            const unsigned char* p = &rgba[static_cast<std::size_t>((y * w + x) * 4)];
            raw.push_back(p[0]); raw.push_back(p[1]); raw.push_back(p[2]);
        }
    }
    std::vector<unsigned char> z = {0x78, 0x01};
    std::uint32_t a = 1, b = 0;
    for (unsigned char c : raw) { a = (a + c) % 65521; b = (b + a) % 65521; }
    for (std::size_t off = 0; off < raw.size();) {
        const std::size_t n = std::min<std::size_t>(65535, raw.size() - off);
        z.push_back(off + n >= raw.size() ? 1 : 0);
        z.push_back(n & 0xFF); z.push_back((n >> 8) & 0xFF);
        z.push_back(~n & 0xFF); z.push_back((~n >> 8) & 0xFF);
        z.insert(z.end(), raw.begin() + static_cast<std::ptrdiff_t>(off), raw.begin() + static_cast<std::ptrdiff_t>(off + n));
        off += n;
    }
    const std::uint32_t adler = (b << 16) | a;
    for (int i = 3; i >= 0; --i) z.push_back((adler >> (i * 8)) & 0xFF);
    std::ofstream out(path, std::ios::binary);
    if (!out) return false;
    auto u32 = [&](std::uint32_t v) { unsigned char c[4] = {static_cast<unsigned char>(v >> 24), static_cast<unsigned char>(v >> 16),
                                                            static_cast<unsigned char>(v >> 8), static_cast<unsigned char>(v)}; out.write(reinterpret_cast<char*>(c), 4); };
    auto chunk = [&](const char* type, const std::vector<unsigned char>& data) {
        u32(static_cast<std::uint32_t>(data.size()));
        std::vector<unsigned char> td(type, type + 4);
        td.insert(td.end(), data.begin(), data.end());
        out.write(reinterpret_cast<const char*>(td.data()), static_cast<std::streamsize>(td.size()));
        u32(crc32(td.data(), td.size()) ^ 0xFFFFFFFFu);
    };
    const unsigned char sig[8] = {137, 80, 78, 71, 13, 10, 26, 10};
    out.write(reinterpret_cast<const char*>(sig), 8);
    std::vector<unsigned char> ihdr = {static_cast<unsigned char>(w >> 24), static_cast<unsigned char>(w >> 16), static_cast<unsigned char>(w >> 8),
                                       static_cast<unsigned char>(w), static_cast<unsigned char>(h >> 24), static_cast<unsigned char>(h >> 16),
                                       static_cast<unsigned char>(h >> 8), static_cast<unsigned char>(h), 8, 2, 0, 0, 0};
    chunk("IHDR", ihdr);
    chunk("IDAT", z);
    chunk("IEND", {});
    return true;
}

struct Options {
    std::string shot;
    std::string page = "overview";
    std::string tab;            // profile tab: summary, evidence, behavior, identity
    std::string player;         // player to open on the Players page
    std::string search;         // open the search palette with this query
    std::string section;        // settings section name
    int theme = 0, accent = 0;
    int w = 1600, h = 1000;
    int mx = -1, my = -1;
    bool hud = false;
    bool activation = false;
    bool onboarding = false;
    int onboardingStep = 0;
    int frames = 150;
    bool clickAt = false;
    double scale = 1.0;
    float wheel = 0.f;                  // wheel notches at the --mouse position on frame 3
    int dragX0 = -1, dragY0 = -1, dragX1 = -1, dragY1 = -1;   // press, move, keep holding
    bool release = false;               // release the drag 20 frames before the capture
    std::vector<std::string> options;   // App::previewOption
    int transitionTo = -1;              // capture a theme transition in progress
    int transitionFrames = 8;
    std::string gallery;                // P7B: render a gallery scene with the toolkit alone
    std::string raw;                    // … and write its captures as raw RGBA
    // P7C.
    std::string ui = "rust";            // rust (the driver, as Vigil.dll), cpp (diagnostics.cppUi), compare
    std::string script;                 // timed input (workflows, keyboard): "F action args" per line
    std::string dump;                   // after the capture: marks, settings, records and host actions
    std::vector<std::string> traces;    // focus, state, search:<query>, after the capture
    int failAt = -1;                    // frame at which the Rust UI is told to panic (take-over tests)
    int failPlace = 1;                  // 1 frame, 2 input, 3 command, 4 marks application
    bool fixedClock = false;            // the simulation's start at a fixed time (workflow comparisons)
    std::string data;                   // the scratch data folder (default %TEMP%\vigil-preview)
    int restartAt = -1;                 // frame at which the Rust engine panics once (the host restarts it; B1)
    bool requireFbo = false;            // exit 77 without framebuffer objects (the instruments: CTest skips)
};

// ── The interfaces under test (RUST_PLAN.md P7C) ─────────────────────────────────────────────
// --ui rust (default) and --ui cpp go through the UI driver exactly as Vigil.dll does; --ui compare
// drives the C++ App and the Rust interface side by side, from the same frames and the same input,
// each into its own capture (P7C_PLAN.md §3.1).
struct Uis {
    std::string mode = "rust";
    shadow::UiDriver driver;
    shadow::RustUi rust;            // compare mode only
    shadow::EngineHost* host = nullptr;
    bool compare() const { return mode == "compare"; }
    ui::App& cpp() { return ui::App::instance(); }
    VigilRsEngine* engine() const { return host && host->running() ? host->rust().handle() : nullptr; }

    void open() { if (compare()) { cpp().open(); rust.command(1); } else driver.open(); }
    void requestClose() { if (compare()) { cpp().requestClose(); rust.command(2); } else driver.requestClose(); }
    bool isOpen() { return compare() ? cpp().isOpen() : driver.isOpen(); }
    bool textInputActive() { return compare() ? cpp().textInputActive() : driver.textInputActive(); }
    ui::Cursor cursor() { return compare() ? cpp().cursor() : driver.cursor(); }
    void openTo(const std::string& p, const std::string& k, const std::string& t, const std::string& s) {
        if (compare()) { cpp().openTo(p, k, t, s); rust.command(6, p, k, t, s); } else driver.openTo(p, k, t, s);
    }
    void openSearch(const std::string& q) { if (compare()) { cpp().openSearch(q); rust.command(7, q); } else driver.openSearch(q); }
    void previewOption(const std::string& o) { if (compare()) { cpp().previewOption(o); rust.command(8, o); } else driver.previewOption(o); }
    void showActivation() { if (compare()) { cpp().showActivation(); rust.command(9); } else driver.showActivation(); }
    void notify(const std::string& t, const std::string& b) { if (compare()) { cpp().notify(t, b); rust.command(10, t, b); } else driver.notify(t, b); }
    void onMouseMove(int x, int y) { if (compare()) { cpp().onMouseMove(x, y); rust.input(1, x, y, 0, 0, 0.0); } else driver.onMouseMove(x, y); }
    void onMouseButton(int b, bool d, int x, int y) {
        if (compare()) { cpp().onMouseButton(b, d, x, y); rust.input(2, b, d ? 1 : 0, x, y, 0.0); } else driver.onMouseButton(b, d, x, y);
    }
    void onMouseWheel(float n) { if (compare()) { cpp().onMouseWheel(n); rust.input(3, 0, 0, 0, 0, n); } else driver.onMouseWheel(n); }
    void onChar(unsigned int c) { if (compare()) { cpp().onChar(c); rust.input(4, static_cast<int>(c), 0, 0, 0, 0.0); } else driver.onChar(c); }
    void onKey(int vk, bool d, bool c, bool s) {
        if (compare()) { cpp().onKey(vk, d, c, s); rust.input(5, vk, d ? 1 : 0, c ? 1 : 0, s ? 1 : 0, 0.0); } else driver.onKey(vk, d, c, s);
    }
    void setEpoch(double epochMs) {
        ui::setEpochOverride(epochMs);
        char buf[64];
        std::snprintf(buf, sizeof(buf), "%.17g", epochMs);
        if (compare()) rust.command(15, buf);
        else if (driver.rust().exists()) driver.rust().command(15, buf);
    }
    std::string trace(std::uint32_t kind, const std::string& arg, bool rustSide) {
        if (!compare()) return driver.trace(kind, arg);
        return rustSide ? rust.trace(engine(), kind, arg) : cpp().trace(kind, arg);
    }
};
Uis* g_uis = nullptr;

LRESULT CALLBACK wndProc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    if (!g_uis) return DefWindowProcA(hwnd, msg, wp, lp);
    Uis& app = *g_uis;
    switch (msg) {
        case WM_CLOSE: PostQuitMessage(0); return 0;
        case WM_MOUSEMOVE: app.onMouseMove(static_cast<short>(LOWORD(lp)), static_cast<short>(HIWORD(lp))); return 0;
        case WM_LBUTTONDOWN: app.onMouseButton(0, true, static_cast<short>(LOWORD(lp)), static_cast<short>(HIWORD(lp))); return 0;
        case WM_LBUTTONUP: app.onMouseButton(0, false, static_cast<short>(LOWORD(lp)), static_cast<short>(HIWORD(lp))); return 0;
        case WM_MOUSEWHEEL: app.onMouseWheel(static_cast<float>(GET_WHEEL_DELTA_WPARAM(wp)) / WHEEL_DELTA); return 0;
        case WM_CHAR: app.onChar(static_cast<unsigned int>(wp)); return 0;
        case WM_KEYDOWN:
            if (wp == VK_ESCAPE && !app.textInputActive()) { if (app.isOpen()) app.requestClose(); else app.open(); return 0; }
            app.onKey(static_cast<int>(wp), true, (GetKeyState(VK_CONTROL) & 0x8000) != 0, (GetKeyState(VK_SHIFT) & 0x8000) != 0);
            return 0;
        case WM_SETCURSOR:
            if (LOWORD(lp) == HTCLIENT) {
                LPCSTR id = IDC_ARROW;
                if (app.cursor() == ui::Cursor::Hand) id = IDC_HAND;
                else if (app.cursor() == ui::Cursor::IBeam) id = IDC_IBEAM;
                SetCursor(LoadCursorA(nullptr, id));
                return TRUE;
            }
            break;
        default: break;
    }
    return DefWindowProcA(hwnd, msg, wp, lp);
}

// The identity tools as Vigil.dll runs them: the Rust services behind the façade (RUST_PLAN P7A),
// here with a fake transport.
shadow::ServicesDriver& demoServices() {
    static shadow::ServicesDriver d;
    return d;
}

// Demo data for the identity tools and utilities so their screens show real states.
void seedDemoServices(const Arena&) {
    using namespace identity;
    Service& s = Service::instance();
    shadow::IdentityHooks hooks;
    hooks.config = [] { return currentConfig(); };
    hooks.fetch = [](const std::string& url, int& status, std::string& body, std::string&) {
        status = 200;
        if (url.find("sessionserver") != std::string::npos) body = R"({"id":"7d3c2e1f0a9b48c7b6d5e4f3a2b1c0d9","name":"Halcyon"})";
        else body = R"({"success":true,"data":[{"name":"Halcyon","distance":0}]})";
        return true;
    };
    if (!demoServices().start(&s, std::move(hooks))) std::printf("the Rust services could not start: %s\n", demoServices().status().reason.c_str());
    // {"profileId":"7d3c2e1f0a9b48c7b6d5e4f3a2b1c0d9","profileName":"Halcyon","textures":{"SKIN":{"url":"http://textures.minecraft.net/texture/9f2e"}}}
    const std::string textures =
        "eyJwcm9maWxlSWQiOiI3ZDNjMmUxZjBhOWI0OGM3YjZkNWU0ZjNhMmIxYzBkOSIsInByb2ZpbGVOYW1lIjoiSGFsY3lvbiIsInRleHR1cmVzIjp7"
        "IlNLSU4iOnsidXJsIjoiaHR0cDovL3RleHR1cmVzLm1pbmVjcmFmdC5uZXQvdGV4dHVyZS85ZjJlIn19fQ==";
    s.observe("0b4f2ba3-6c5d-1e8f-9a0b-1c2d3e4f5a6b", "Disguised", "0b4f2ba3-6c5d-1e8f-9a0b-1c2d3e4f5a6b", textures);

    using utilities::Activity;
    using utilities::Kind;
    Activity::instance().add(Kind::AutoWho, "Sent /who as the game started");
    Activity::instance().add(Kind::PartyChat, "Party of 3 joined: Kestrel, Nimbus, Vale", true);
    Activity::instance().add(Kind::PartyQueue, "Queue party of 2 (ids 4601\xE2\x80\x93" "4602)", true);
    Activity::instance().add(Kind::FastBuy, "Bought from Quick Buy slot 19");
    utilities::LiveState live;
    live.hypixel = true;
    live.chatReader = true;
    live.bedwarsPregame = true;
    live.mode = "Doubles";
    live.queueMaxParty = 2;
    utilities::setLiveState(live);
}

// The GL state the interfaces must leave as they found it (the take-over tests, P7C_PLAN.md V5).
std::string glState() {
    auto geti = [](GLenum e) { GLint v = 0; glGetIntegerv(e, &v); return static_cast<long>(v); };
    GLint vp[4] = {};
    glGetIntegerv(GL_VIEWPORT, vp);
    char buf[512];
    std::snprintf(buf, sizeof(buf),
                  "modelview %ld projection %ld texture %ld attrib %ld client %ld tex2d %ld blend %ld scissor %ld depth %ld viewport %d %d %d %d "
                  "program %ld fbo %ld",
                  geti(0x0BA3 /*GL_MODELVIEW_STACK_DEPTH*/), geti(0x0BA4 /*GL_PROJECTION_STACK_DEPTH*/), geti(0x0BA5 /*GL_TEXTURE_STACK_DEPTH*/),
                  geti(0x0BB0 /*GL_ATTRIB_STACK_DEPTH*/), geti(0x0BB1 /*GL_CLIENT_ATTRIB_STACK_DEPTH*/), geti(GL_TEXTURE_BINDING_2D),
                  geti(GL_BLEND), geti(GL_SCISSOR_TEST), geti(GL_DEPTH_TEST), vp[0], vp[1], vp[2], vp[3], geti(0x8B8D /*GL_CURRENT_PROGRAM*/),
                  geti(0x8CA6 /*GL_DRAW_FRAMEBUFFER_BINDING*/));
    return buf;
}

// A scripted input line: "F action args" (P7C workflows and keyboard traces).
struct ScriptLine {
    int frame = 0;
    std::string action;
    std::vector<std::string> args;
};

std::vector<ScriptLine> readScript(const std::string& path) {
    std::vector<ScriptLine> out;
    std::ifstream in(path);
    std::string line;
    while (std::getline(in, line)) {
        if (!line.empty() && line.back() == '\r') line.pop_back();
        if (line.empty() || line[0] == '#') continue;
        std::istringstream ss(line);
        ScriptLine s;
        if (!(ss >> s.frame >> s.action)) continue;
        std::string rest;
        std::getline(ss, rest);
        // Arguments are separated by '|' when they can hold spaces (text, names); otherwise by spaces.
        if (rest.find('|') != std::string::npos) {
            std::size_t at = 0;
            while (at <= rest.size()) {
                const std::size_t bar = rest.find('|', at);
                std::string a = rest.substr(at, bar == std::string::npos ? std::string::npos : bar - at);
                while (!a.empty() && a.front() == ' ') a.erase(a.begin());
                s.args.push_back(a);
                if (bar == std::string::npos) break;
                at = bar + 1;
            }
        } else {
            std::istringstream as(rest);
            std::string a;
            while (as >> a) s.args.push_back(a);
        }
        out.push_back(s);
    }
    return out;
}

int arg(const ScriptLine& s, std::size_t i, int def = 0) { return i < s.args.size() ? std::atoi(s.args[i].c_str()) : def; }

void runScriptLine(Uis& uis, const ScriptLine& s, Engine& engine) {
    if (s.action == "move") uis.onMouseMove(arg(s, 0), arg(s, 1));
    else if (s.action == "down") uis.onMouseButton(0, true, arg(s, 0), arg(s, 1));
    else if (s.action == "up") uis.onMouseButton(0, false, arg(s, 0), arg(s, 1));
    else if (s.action == "wheel") uis.onMouseWheel(static_cast<float>(std::atof(s.args.empty() ? "0" : s.args[0].c_str())));
    else if (s.action == "key") {
        const bool ctrl = std::find(s.args.begin(), s.args.end(), "ctrl") != s.args.end();
        const bool shift = std::find(s.args.begin(), s.args.end(), "shift") != s.args.end();
        uis.onKey(arg(s, 0), true, ctrl, shift);
        uis.onKey(arg(s, 0), false, false, false);
    } else if (s.action == "char") {
        const std::string text = s.args.empty() ? std::string() : s.args[0];
        for (unsigned char ch : text) uis.onChar(ch);
    } else if (s.action == "open") {
        std::string key;
        if (s.args.size() > 1) {
            for (const auto& pr : engine.session().players()) if (pr.name == s.args[1]) key = pr.key;
        }
        uis.openTo(s.args.empty() ? "overview" : s.args[0], key, s.args.size() > 2 ? s.args[2] : "", s.args.size() > 3 ? s.args[3] : "");
    } else if (s.action == "option") uis.previewOption(s.args.empty() ? "" : s.args[0]);
    else if (s.action == "search") uis.openSearch(s.args.empty() ? "" : s.args[0]);
    else if (s.action == "notify") uis.notify(s.args.empty() ? "" : s.args[0], s.args.size() > 1 ? s.args[1] : "");
    else if (s.action == "set" && s.args.size() > 1) {
        // A setting changed outside the interface (as a settings file reload would).
        if (Setting* st = Settings::instance().find(s.args[0])) {
            if (st->type == SettingType::Text) st->setText(s.args[1]);
            else st->set(std::atof(s.args[1].c_str()));
        }
    } else if (s.action == "close") uis.requestClose();
    else if (s.action == "place" && !s.args.empty()) {
        // A file put in the records' imports folder (the import workflows).
        const std::filesystem::path dir = std::filesystem::path(g_recordsDir) / "imports";
        std::error_code ec;
        std::filesystem::create_directories(dir, ec);
        std::filesystem::copy_file(s.args[0], dir / std::filesystem::path(s.args[0]).filename(), std::filesystem::copy_options::overwrite_existing, ec);
    }
}

// A probe of each interface (focus, state, search:<query>), printed between "trace <side> <probe>" and
// "end trace" (V3, V4).
void emitTraces(Uis& uis, const std::string& mode, const std::string& probe) {
    const std::uint32_t kind = probe == "focus" ? 1u : probe.rfind("search:", 0) == 0 ? 2u : probe == "labels" ? 4u : 3u;
    const std::string arg = kind == 2 ? probe.substr(7) : std::string();
    auto emit = [&](const char* side, const std::string& text) {
        std::printf("trace %s %s\n%s", side, probe.c_str(), text.c_str());
        std::printf("end trace\n");
    };
    if (uis.compare()) {
        emit("cpp", uis.trace(kind, arg, false));
        emit("rust", uis.trace(kind, arg, true));
    } else {
        emit(mode.c_str(), uis.trace(kind, arg, false));
    }
}
// What a workflow left behind: the marks file, every setting, the records folders, the host's actions.
void dumpState(const std::string& dir, const std::string& marksPath, const std::string& recordsDir) {
    std::filesystem::create_directories(dir);
    std::error_code ec;
    std::filesystem::copy_file(marksPath, std::filesystem::path(dir) / "marks.json", std::filesystem::copy_options::overwrite_existing, ec);
    {
        std::ofstream o(std::filesystem::path(dir) / "settings.txt", std::ios::binary);
        for (const auto& s : Settings::instance().all()) {
            char v[64];
            std::snprintf(v, sizeof(v), "%.17g", s->value);
            o << s->key << " = " << v << (s->type == SettingType::Text ? " text " + s->text : "") << "\n";
        }
    }
    {
        std::ofstream o(std::filesystem::path(dir) / "records.txt", std::ios::binary);
        std::vector<std::filesystem::path> files;
        for (const char* sub : {"profiles", "exports", "imports"}) {
            const auto d = std::filesystem::path(recordsDir) / sub;
            if (!std::filesystem::exists(d)) continue;
            for (const auto& e : std::filesystem::directory_iterator(d)) files.push_back(e.path());
        }
        std::sort(files.begin(), files.end());
        for (const auto& p : files) {
            std::ifstream in(p, std::ios::binary);
            std::string body((std::istreambuf_iterator<char>(in)), std::istreambuf_iterator<char>());
            o << "== " << p.parent_path().filename().string() << "/" << p.filename().string() << "\n" << body << "\n";
        }
    }
    {
        std::ofstream o(std::filesystem::path(dir) / "actions.txt", std::ios::binary);
        for (const auto& a : g_actions) o << a << "\n";
    }
}

}  // namespace

int main(int argc, char** argv) {
    Options o;
    for (int i = 1; i < argc; ++i) {
        const std::string a = argv[i];
        auto next = [&]() -> std::string { return i + 1 < argc ? argv[++i] : ""; };
        if (a == "--shot") o.shot = next();
        else if (a == "--page") o.page = next();
        else if (a == "--tab") o.tab = next();
        else if (a == "--player") o.player = next();
        else if (a == "--search") o.search = next();
        else if (a == "--section") o.section = next();
        else if (a == "--theme") o.theme = std::atoi(next().c_str());
        else if (a == "--accent") o.accent = std::atoi(next().c_str());
        else if (a == "--size") std::sscanf(next().c_str(), "%dx%d", &o.w, &o.h);
        else if (a == "--mouse") std::sscanf(next().c_str(), "%d,%d", &o.mx, &o.my);
        else if (a == "--click") o.clickAt = true;
        else if (a == "--hud") o.hud = true;
        else if (a == "--activation") o.activation = true;
        else if (a == "--onboarding") { o.onboarding = true; o.onboardingStep = std::atoi(next().c_str()); }
        else if (a == "--frames") o.frames = std::atoi(next().c_str());
        else if (a == "--scale") o.scale = std::atof(next().c_str());
        else if (a == "--wheel") o.wheel = static_cast<float>(std::atof(next().c_str()));
        else if (a == "--drag") std::sscanf(next().c_str(), "%d,%d,%d,%d", &o.dragX0, &o.dragY0, &o.dragX1, &o.dragY1);
        else if (a == "--release") o.release = true;
        else if (a == "--option") o.options.push_back(next());
        else if (a == "--transition-to") o.transitionTo = std::atoi(next().c_str());
        else if (a == "--transition-frames") o.transitionFrames = std::atoi(next().c_str());
        else if (a == "--gallery") o.gallery = next();
        else if (a == "--raw") o.raw = next();
        else if (a == "--ui") o.ui = next();
        else if (a == "--script") o.script = next();
        else if (a == "--dump") o.dump = next();
        else if (a == "--trace") o.traces.push_back(next());
        else if (a == "--fail-at") std::sscanf(next().c_str(), "%d:%d", &o.failAt, &o.failPlace);
        else if (a == "--fixed-clock") o.fixedClock = true;
        else if (a == "--data") o.data = next();
        else if (a == "--restart-at") o.restartAt = std::atoi(next().c_str());
        else if (a == "--require-fbo") o.requireFbo = true;
    }
    // RUST_PLAN.md P7B: the toolkit alone, interpreting a gallery scene (gallery.h); no engine, no app.
    if (!o.gallery.empty()) {
        ui::setSoundOutputEnabled(false);
        return vigil::preview::runGallery(o.gallery, o.theme, o.scale, o.shot, o.raw, writePng);
    }
    if (o.ui != "rust" && o.ui != "cpp" && o.ui != "compare") {
        std::printf("--ui must be rust, cpp or compare\n");
        return 2;
    }

    // Engine + settings (in a temporary directory so the preview never touches real data).
    // --data: a folder of its own (parallel runs of the instruments must not share one).
    const std::string tmp = o.data.empty() ? (std::filesystem::temp_directory_path() / "vigil-preview").string() : o.data;
    std::filesystem::create_directories(tmp);
    log::init(tmp);
    log::write("vigil", "Vigil preview starting");
    log::write("runtime", "sampler: resolved=1 serverPos=1 head=1 potions=1 attribute=1 blocks=1 item=1 swing=1 hurt=1");
    log::write("runtime", "present hook: 1 import slots patched");
    log::write("runtime", "window procedure hooked");
    // The engine as Vigil.dll runs it: the Rust engine behind the engine host (RUST_PLAN.md P5); the
    // C++ UI reads its view, the Rust UI the engine itself (P7C).
    shadow::EngineHost engineHost;
    engineHost.initialize();
    Engine& engine = engineHost.engine();
    registerEngineSettings(Settings::instance(), engine.schema());
    // Like the runtime: the engine receives the registry's values between frames.
    SettingsSync settingsSync;
    // Like Runtime::followEngine: after the host restarted a failed engine, the C++ UI follows the
    // fresh one (B1; the Rust UI follows it through the generation it is given each frame).
    std::uint64_t followedGeneration = 0;
    auto engineFrame = [&](const WorldFrame& frame) {
        settingsSync.sync(engine, Settings::instance());
        engineHost.frame(frame);
        if (engineHost.engineGeneration() != followedGeneration) {
            followedGeneration = engineHost.engineGeneration();
            ui::App::instance().setEngine(&engineHost.engine());
        }
    };
    PreviewHost host;
    host.engine = &engine;
    static Uis uis;
    uis.mode = o.ui;
    uis.host = &engineHost;
    g_uis = &uis;
    g_clearWorld = uis.compare();
    ui::App::instance().initialize(&host, &engine);
    Settings::instance().find("ui.theme")->set(o.theme);
    Settings::instance().find("ui.accent")->set(o.accent);
    Settings::instance().find("ui.onboarded")->set(o.onboarding ? 0.0 : 1.0);
    Settings::instance().find("ui.scale")->set(o.scale);
    // Marks: one confirmed player and one watched player, in a scratch file the Rust engine loads
    // when it starts (below), as it loads the user's file in the game.
    shadow::HostFiles files;
    files.marksPath = (std::filesystem::path(tmp) / "marks.json").string();
    {
        std::remove(files.marksPath.c_str());
        detection::Marks marks;
        marks.setPath(files.marksPath);
        marks.confirm(Arena::uuidOf(4), "Kestrel", {"KillAura"}, 82.f);
        marks.setNote(Arena::uuidOf(4), "Snaps onto targets every fight; reported after game 2.");
        marks.setWatch(Arena::uuidOf(7), "Morrow", true);
        marks.setWatch("5f1c0063-7a2b-4c3d-9e8f-000000999999", "Halloway", true);   // not seen this session
        marks.setExempt(Arena::uuidOf(8), "", true);                                  // a friend in the arena
        marks.addByName("Vexley", detection::MarkKind::Confirm);                       // added by name, never seen
    }
    // Interface sounds are never played by the harness; records live in a scratch folder.
    ui::setSoundOutputEnabled(false);
    const std::string rec = (std::filesystem::path(tmp) / "records").string();
    g_recordsDir = rec;
    {
        std::error_code ec;
        std::filesystem::remove_all(rec, ec);
        ui::RecordsService::instance().configure(rec);
    }

    // Window + GL context.
    WNDCLASSA wc{};
    wc.style = CS_OWNDC;
    wc.lpfnWndProc = wndProc;
    wc.hInstance = GetModuleHandleA(nullptr);
    wc.lpszClassName = "VigilPreview";
    wc.hCursor = LoadCursorA(nullptr, IDC_ARROW);
    RegisterClassA(&wc);
    RECT r{0, 0, o.w, o.h};
    AdjustWindowRect(&r, WS_OVERLAPPEDWINDOW, FALSE);
    HWND hwnd = CreateWindowA("VigilPreview", "Vigil Preview", WS_OVERLAPPEDWINDOW, CW_USEDEFAULT, CW_USEDEFAULT, r.right - r.left,
                              r.bottom - r.top, nullptr, nullptr, wc.hInstance, nullptr);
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
    wglMakeCurrent(dc, rc);
    ui::glx::load();

    // Fast-forward the arena so the session has history.
    Arena arena;
    seedDemoServices(arena);
    const int warmTicks = 20 * 240;
    // A fixed start (--fixed-clock) makes two runs' engine clocks equal (the workflow comparisons).
    const double start = (o.fixedClock ? 1.0e6 : qpcMs()) - warmTicks * 50.0;
    // Its "detections" lines go to the preview's temporary log, as the C++ engine's did.
    engineHost.start(files, shadow::HostOptions{}, [&](Engine& e) { settingsSync.sync(e, Settings::instance()); }, start);
    if (!engineHost.running()) std::printf("[preview] %s\n", engineHost.status().reason.c_str());
    Tick tick = 0;
    arena.previousGame = true;   // the first minute is an earlier game in another world
    for (; tick < warmTicks; ++tick) {
        if (tick == 20 * 60) arena.endPreviousGame();
        arena.step(tick);
        engineFrame(arena.frame(tick, start + tick * 50.0));
    }
    // A saved profile for Records → Saved, written as an earlier game start would have: by a store of
    // its own, so that neither interface's store knows it before it rescans the folder (P7C: both
    // interfaces start from the same state).
    for (const auto& pr : engine.session().players()) {
        if (pr.name != "Kestrel") continue;
        const std::filesystem::path d(rec);
        detection::SnapshotStore earlier;
        earlier.setDirectories((d / "profiles").string(), (d / "exports").string(), (d / "imports").string());
        std::string id, err;
        if (!earlier.save(detection::captureSnapshot(engine, pr), detection::CheckCatalog::of(engine), id, err)) {
            std::printf("[preview] the saved profile could not be written: %s\n", err.c_str());
        }
    }

    // The interfaces (RUST_PLAN.md P7C): the driver as Vigil.dll runs it, or both side by side.
    if (uis.compare()) {
        if (!uis.rust.create(&host, files.marksPath)) {
            std::printf("[preview] the Rust UI could not start: %s\n", uis.rust.failure().c_str());
            return 1;
        }
        uis.rust.command(13, rec);
    } else {
        uis.driver.start(&host, &engineHost, o.ui == "cpp", files.marksPath);
        uis.driver.configureRecords(rec);
        if (o.ui == "rust" && uis.driver.mode() != shadow::UiDriver::Mode::Rust) {
            std::printf("[preview] %s\n", uis.driver.status().reason.c_str());
        }
    }
    const auto script = o.script.empty() ? std::vector<ScriptLine>{} : readScript(o.script);
    if (!o.hud && !o.activation) uis.open();
    auto key = [&](int vk, bool ctrl) { uis.onKey(vk, true, ctrl, false); };

    if (!o.shot.empty()) {
        ui::setPreviewMode(true);
        if (uis.compare()) uis.rust.command(12, "1");
        else uis.driver.setPreviewMode(true);
        unsigned int colorTex = 0;
        const unsigned int fbo = ui::glx::createFramebuffer(o.w, o.h, colorTex);
        if (!fbo && o.requireFbo) {
            // GDI's software OpenGL 1.1 (hosted runners): the instruments report the test skipped (a
            // plain capture still renders into the window, as before).
            std::fprintf(stderr, "no framebuffer objects\n");
            demoServices().shutdown();
            return 77;
        }
        double now = o.fixedClock ? 2.0e6 : qpcMs();
        const double nowStart = now;
        const double epochStart = ui::epochNowMs();
        if (o.activation) uis.showActivation();
        // --restart-at: the engine panics once inside its guard; the host restarts it (P7C_PLAN.md V9).
        bool restartNow = false;
        ULONG64 cycles = 0, cyclesPeak = 0, cycleFrames = 0, cyclesCpp = 0, cyclesRust = 0;
        engineHost.afterRustCall = [&restartNow](shadow::RustEngine& r) {
            if (restartNow) { restartNow = false; r.selftestPanic(); }
        };
        std::vector<unsigned char> pxCpp, pxRust;
        std::string glBefore, glAfter;
        for (int f = 0; f < o.frames; ++f) {
            // Keep the simulation running in real time during the capture.
            arena.step(tick);
            engineFrame(arena.frame(tick, start + tick * 50.0));
            ++tick;
            now += 1000.0 / 60.0;
            // One wall-clock value per frame for both interfaces (their "ago" labels; P7C).
            uis.setEpoch(epochStart + (now - nowStart));
            if (f == 1 && !o.hud && !o.activation) {
                std::string playerKey;
                if (!o.player.empty()) {
                    for (const auto& pr : engine.session().players()) if (pr.name == o.player) playerKey = pr.key;
                }
                uis.openTo(o.page, playerKey, o.tab, o.section);
                if (!o.search.empty()) uis.openSearch(o.search == "-" ? "" : o.search);
                for (const auto& opt : o.options) uis.previewOption(opt);
            }
            for (const ScriptLine& s : script) {
                if (s.frame != f) continue;
                if (s.action == "trace") emitTraces(uis, o.ui, s.args.empty() ? "state" : s.args[0]);
                else runScriptLine(uis, s, engine);
            }
            if (o.transitionTo >= 0 && f == o.frames - 1 - o.transitionFrames) Settings::instance().find("ui.theme")->set(o.transitionTo);
            if (o.mx >= 0 && (o.dragX0 < 0 || f < o.frames / 3)) uis.onMouseMove(o.mx, o.my);
            if (o.wheel != 0.f && f == 3) uis.onMouseWheel(o.wheel);
            if (o.clickAt && f == o.frames / 2) { uis.onMouseButton(0, true, o.mx, o.my); }
            if (o.clickAt && f == o.frames / 2 + 1) { uis.onMouseButton(0, false, o.mx, o.my); }
            if (o.dragX0 >= 0) {
                // Press at the start point, glide to the end point over 40 frames, keep holding.
                const int f0 = o.frames / 3, f1 = f0 + 40, fr = o.frames - 20;
                if (f == f0) uis.onMouseButton(0, true, o.dragX0, o.dragY0);
                if (f > f0 && f <= f1) {
                    const float k = static_cast<float>(f - f0) / (f1 - f0);
                    uis.onMouseMove(static_cast<int>(o.dragX0 + (o.dragX1 - o.dragX0) * k), static_cast<int>(o.dragY0 + (o.dragY1 - o.dragY0) * k));
                }
                if (o.release && f == fr) uis.onMouseButton(0, false, o.dragX1, o.dragY1);
            }
            if (o.onboarding && o.onboardingStep > 0 && f > 2 && f <= 2 + o.onboardingStep) key(VK_RIGHT, false);
            // Take-over tests: the Rust UI is told to panic at this frame (in its frame, input, command or
            // marks application); the GL state around that frame must not change.
            if (f == o.restartAt) restartNow = true;
            if (f == 60 && !uis.compare()) uis.driver.resetTiming();   // the cost of steady frames (V11)
            const bool failing = !uis.compare() && o.failAt == f;
            if (!uis.compare() && o.failPlace == 4 && f == o.failAt - 1) uis.onMouseButton(0, true, 1181, 234);
            if (failing) {
                uis.driver.rust().selftestPanic(static_cast<std::uint32_t>(o.failPlace));
                // The failing input is Ctrl+3 (Records): the interface that takes over must receive the
                // very event the Rust interface failed on (and the key's release after it).
                if (o.failPlace == 2) {
                    uis.onKey('3', true, true, false);
                    uis.onKey('3', false, false, false);
                }
                if (o.failPlace == 3) uis.previewOption("details");
                // A marks edit in this frame (the watch button of the open profile, pressed the frame before).
                if (o.failPlace == 4) uis.onMouseButton(0, false, 1181, 234);
            }
            const bool last = f == o.frames - 1;
            drawWorld(o.w, o.h, now / 1000.0);
            if (failing) glBefore = glState();
            if (uis.compare()) {
                // V11: each interface's CPU cycles in the same frame, from the same state, the order
                // alternating from frame to frame (the last frame draws C++ first, for the captures).
                const std::uint64_t gen = engineHost.engineGeneration();
                const bool measured = f >= 60 && !last;
                auto timed = [&](ULONG64& acc, auto&& draw) {
                    ULONG64 c0 = 0, c1 = 0;
                    QueryThreadCycleTime(GetCurrentThread(), &c0);
                    const bool ok = draw();
                    QueryThreadCycleTime(GetCurrentThread(), &c1);
                    if (measured) acc += c1 - c0;
                    return ok;
                };
                auto drawCpp = [&]() { uis.cpp().render(o.w, o.h, now, true); return true; };
                auto drawRust = [&]() { return uis.rust.render(uis.engine(), gen, o.w, o.h, now, true); };
                bool rustOk = true;
                if (!last && f % 2 == 1) {
                    rustOk = timed(cyclesRust, drawRust);
                    drawWorld(o.w, o.h, now / 1000.0);
                    timed(cyclesCpp, drawCpp);
                } else {
                    timed(cyclesCpp, drawCpp);
                    if (last) {
                        pxCpp.resize(static_cast<std::size_t>(o.w) * o.h * 4);
                        glReadPixels(0, 0, o.w, o.h, GL_RGBA, GL_UNSIGNED_BYTE, pxCpp.data());
                    }
                    drawWorld(o.w, o.h, now / 1000.0);
                    rustOk = timed(cyclesRust, drawRust);
                }
                if (measured) ++cycleFrames;
                if (!rustOk) {
                    std::printf("[preview] the Rust UI failed: %s\n", uis.rust.failure().c_str());
                    return 1;
                }
            } else {
                // The interface's CPU cycles on this thread (V11: not disturbed by other processes).
                ULONG64 c0 = 0, c1 = 0;
                QueryThreadCycleTime(GetCurrentThread(), &c0);
                uis.driver.render(o.w, o.h, now, true);
                QueryThreadCycleTime(GetCurrentThread(), &c1);
                if (f >= 60) {
                    cycles += c1 - c0;
                    cyclesPeak = std::max<ULONG64>(cyclesPeak, c1 - c0);
                    ++cycleFrames;
                }
            }
            if (failing) {
                glAfter = glState();
                std::printf("glstate before %s\nglstate after  %s\nglstate equal %s\n", glBefore.c_str(), glAfter.c_str(),
                            glBefore == glAfter ? "yes" : "no");
            }
        }
        std::vector<unsigned char> px(static_cast<std::size_t>(o.w) * o.h * 4);
        glReadPixels(0, 0, o.w, o.h, GL_RGBA, GL_UNSIGNED_BYTE, px.data());
        bool ok = true;
        if (uis.compare()) {
            pxRust = px;
            std::uint64_t differing = 0;
            std::vector<unsigned char> diff(px.size(), 0);
            for (std::size_t i = 0; i + 3 < px.size(); i += 4) {
                const bool d = pxCpp[i] != pxRust[i] || pxCpp[i + 1] != pxRust[i + 1] || pxCpp[i + 2] != pxRust[i + 2] || pxCpp[i + 3] != pxRust[i + 3];
                if (d) { ++differing; diff[i] = 255; diff[i + 3] = 255; }
                else { diff[i] = diff[i + 1] = diff[i + 2] = static_cast<unsigned char>(pxCpp[i + 1] / 4); diff[i + 3] = 255; }
            }
            const std::string base = o.shot.size() > 4 && o.shot.substr(o.shot.size() - 4) == ".png" ? o.shot.substr(0, o.shot.size() - 4) : o.shot;
            ok = writePng(base + "-cpp.png", o.w, o.h, pxCpp) && writePng(base + "-rust.png", o.w, o.h, pxRust);
            if (differing) ok = ok && writePng(base + "-diff.png", o.w, o.h, diff);
            if (cycleFrames) {
                std::printf("compare cycles: cpp avg %.0f, rust avg %.0f over %llu frames\n", static_cast<double>(cyclesCpp) / cycleFrames,
                            static_cast<double>(cyclesRust) / cycleFrames, static_cast<unsigned long long>(cycleFrames));
            }
            std::printf("compare: %llu differing pixels of %llu\n", static_cast<unsigned long long>(differing),
                        static_cast<unsigned long long>(px.size() / 4));
        } else {
            ok = writePng(o.shot, o.w, o.h, px);
            std::printf("%s %s (%dx%d)\n", ok ? "wrote" : "FAILED", o.shot.c_str(), o.w, o.h);
            std::printf("interface: %s\n", uis.driver.status().mode.c_str());
            const ui::InterfaceInfo ii = uis.driver.status();
            std::printf("interface cost: avg %.2f us, peak %.2f us over %llu frames\n", ii.avgMicros, ii.peakMicros,
                        static_cast<unsigned long long>(ii.frames));
            std::printf("interface cycles: avg %.0f, peak %llu over %llu frames\n", cycleFrames ? static_cast<double>(cycles) / cycleFrames : 0.0,
                        static_cast<unsigned long long>(cyclesPeak), static_cast<unsigned long long>(cycleFrames));
        }
        // Traces (V3, V4): after the capture, from each interface.
        for (const std::string& t : o.traces) emitTraces(uis, o.ui, t);
        {
            // P7C_PLAN.md V6: the marks edits of the Rust UI reach the view by ordinary updates (0 repairs).
            const shadow::HostStatus hs = engineHost.status();
            std::printf("engine host: %llu view updates, %llu checks, %u repairs, %u restarts%s%s\n", static_cast<unsigned long long>(hs.viewUpdates),
                        static_cast<unsigned long long>(hs.viewChecks), hs.viewRepairs, hs.restarts, hs.lastRepair.empty() ? "" : "; last repair: ",
                        hs.lastRepair.c_str());
        }
        if (!o.dump.empty()) dumpState(o.dump, files.marksPath, rec);
        ui::glx::deleteFramebuffer(fbo, colorTex);
        demoServices().shutdown();
        return ok ? 0 : 1;
    }

    uis.openTo(o.page, "", "", "");
    ShowWindow(hwnd, SW_SHOW);
    MSG msg;
    double nextTick = qpcMs();
    for (;;) {
        while (PeekMessageA(&msg, nullptr, 0, 0, PM_REMOVE)) {
            if (msg.message == WM_QUIT) { demoServices().shutdown(); return 0; }
            TranslateMessage(&msg);
            DispatchMessageA(&msg);
        }
        const double now = qpcMs();
        while (now >= nextTick) {
            arena.step(tick);
            engineFrame(arena.frame(tick, start + tick * 50.0));
            ++tick;
            nextTick += 50.0;
        }
        RECT cr;
        GetClientRect(hwnd, &cr);
        drawWorld(cr.right, cr.bottom, now / 1000.0);
        if (uis.compare()) {
            uis.rust.render(uis.engine(), engineHost.engineGeneration(), cr.right, cr.bottom, now, true);
        } else {
            uis.driver.render(cr.right, cr.bottom, now, true);
        }
        SwapBuffers(dc);
        Settings::instance().tick(now);
    }
}
