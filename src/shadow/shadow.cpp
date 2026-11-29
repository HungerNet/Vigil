#include "shadow.h"

#include "../core/json.h"
#include "../core/log.h"
#include "digest.h"
#include "dump.h"

#include <algorithm>
#include <chrono>
#include <cstdio>
#include <ctime>
#include <filesystem>
#include <fstream>

#if VIGIL_SHADOW_RUST
#include "../detection/trace.h"
#include "vigil_rs.h"

#include <cstddef>
#endif

namespace vigil::shadow {

using namespace vigil::detection;

std::string Shadow::marksDocument(const Marks& marks) {
    // Marks::save, field for field (marks.cpp), over the marks in memory: a read-only store (a file
    // written by a newer Vigil) is mirrored too, although it is never saved.
    json::Value root = json::Value::object();
    root["format"] = json::Value(Marks::kFormat);
    json::Value& players = root["players"];
    players = json::Value::object();
    // Marks::all() is in display order; save() writes std::map (key) order.
    std::vector<Mark> all = marks.all();
    std::sort(all.begin(), all.end(), [](const Mark& a, const Mark& b) { return a.key < b.key; });
    for (const Mark& m : all) {
        json::Value& p = players[m.key];
        p = json::Value::object();
        p["name"] = json::Value(m.name);
        if (!m.uuid.empty()) p["uuid"] = json::Value(m.uuid);
        p["watch"] = json::Value(m.watch);
        p["confirmed"] = json::Value(m.confirmed);
        p["exempt"] = json::Value(m.exempt);
        p["added"] = json::Value(m.addedEpochMs);
        if (m.confirmed) p["confirmedAt"] = json::Value(m.confirmedAtEpochMs);
        if (m.confirmed && m.confidenceAtConfirm >= 0.f) p["confidenceAtConfirm"] = json::Value(static_cast<double>(m.confidenceAtConfirm));
        if (m.exempt) p["exemptAt"] = json::Value(m.exemptAtEpochMs);
        p["updated"] = json::Value(m.updatedEpochMs);
        if (!m.note.empty()) p["note"] = json::Value(m.note);
        if (!m.origin.empty()) p["origin"] = json::Value(m.origin);
        json::Value& reasons = p["reasons"];
        reasons = json::Value::array();
        for (const auto& r : m.reasons) reasons.push(json::Value(r));
    }
    return json::write(root, 1);
}

#if VIGIL_SHADOW_RUST

namespace {

// The digests' own step (digest.cpp), over the layout description (vigil-ffi abi.rs `layout`).
std::uint64_t foldAll(const std::vector<std::uint64_t>& v) {
    std::uint64_t h = 1469598103934665603ull;
    for (std::uint64_t x : v) {
        h = (h ^ x) * 1099511628211ull;
        h ^= h >> 32;
    }
    return h;
}

#define VR_SIZE(T) v.push_back(sizeof(T)); v.push_back(alignof(T))
#define VR_AT(T, f) v.push_back(offsetof(T, f))

std::uint64_t localLayoutDigest() {
    std::vector<std::uint64_t> v;
    VR_SIZE(VigilRsStr);
    VR_AT(VigilRsStr, ptr); VR_AT(VigilRsStr, len);
    VR_SIZE(VigilRsPlayerFrame);
    VR_AT(VigilRsPlayerFrame, entity_id); VR_AT(VigilRsPlayerFrame, held_item); VR_AT(VigilRsPlayerFrame, swing_progress);
    VR_AT(VigilRsPlayerFrame, hurt_time); VR_AT(VigilRsPlayerFrame, potion_speed); VR_AT(VigilRsPlayerFrame, potion_slowness);
    VR_AT(VigilRsPlayerFrame, potion_jump_boost); VR_AT(VigilRsPlayerFrame, potion_count); VR_AT(VigilRsPlayerFrame, block_below);
    VR_AT(VigilRsPlayerFrame, block_above_head); VR_AT(VigilRsPlayerFrame, ping_ms); VR_AT(VigilRsPlayerFrame, yaw);
    VR_AT(VigilRsPlayerFrame, pitch); VR_AT(VigilRsPlayerFrame, health); VR_AT(VigilRsPlayerFrame, pos);
    VR_AT(VigilRsPlayerFrame, move_speed_attribute); VR_AT(VigilRsPlayerFrame, uuid); VR_AT(VigilRsPlayerFrame, name);
    VR_AT(VigilRsPlayerFrame, is_local); VR_AT(VigilRsPlayerFrame, is_teammate); VR_AT(VigilRsPlayerFrame, server_position);
    VR_AT(VigilRsPlayerFrame, on_ground); VR_AT(VigilRsPlayerFrame, sprinting); VR_AT(VigilRsPlayerFrame, sneaking);
    VR_AT(VigilRsPlayerFrame, using_item); VR_AT(VigilRsPlayerFrame, blocking); VR_AT(VigilRsPlayerFrame, invisible);
    VR_AT(VigilRsPlayerFrame, riding); VR_AT(VigilRsPlayerFrame, in_water); VR_AT(VigilRsPlayerFrame, in_lava);
    VR_AT(VigilRsPlayerFrame, on_ladder); VR_AT(VigilRsPlayerFrame, in_web); VR_AT(VigilRsPlayerFrame, dead);
    VR_AT(VigilRsPlayerFrame, swing_in_progress); VR_AT(VigilRsPlayerFrame, potions_known); VR_AT(VigilRsPlayerFrame, potion_particles);
    VR_AT(VigilRsPlayerFrame, sprint_modifier); VR_AT(VigilRsPlayerFrame, wall_near); VR_AT(VigilRsPlayerFrame, wall_mask);
    VR_AT(VigilRsPlayerFrame, burning); VR_AT(VigilRsPlayerFrame, tab_known); VR_AT(VigilRsPlayerFrame, tab_listed);
    VR_SIZE(VigilRsFrame);
    VR_AT(VigilRsFrame, tick); VR_AT(VigilRsFrame, time_ms); VR_AT(VigilRsFrame, skipped_ticks); VR_AT(VigilRsFrame, context);
    VR_AT(VigilRsFrame, world_changed); VR_AT(VigilRsFrame, context_detail); VR_AT(VigilRsFrame, players);
    VR_AT(VigilRsFrame, player_count); VR_AT(VigilRsFrame, chat); VR_AT(VigilRsFrame, chat_count);
    VR_SIZE(VigilRsBuffer);
    VR_AT(VigilRsBuffer, ptr); VR_AT(VigilRsBuffer, len);
    return foldAll(v);
}

#undef VR_SIZE
#undef VR_AT

VigilRsStr str(const std::string& s) { return {reinterpret_cast<const std::uint8_t*>(s.data()), s.size()}; }

std::uint8_t b(bool v) { return v ? 1 : 0; }

std::string hex(std::uint64_t v) {
    char buf[24];
    std::snprintf(buf, sizeof(buf), "%016llx", static_cast<unsigned long long>(v));
    return buf;
}

std::string localStamp() {
    const std::time_t now = std::time(nullptr);
    std::tm tmv{};
    localtime_s(&tmv, &now);
    char buf[32];
    std::strftime(buf, sizeof(buf), "%Y%m%d-%H%M%S", &tmv);
    return buf;
}

std::vector<std::string> splitLines(const std::string& s) {
    std::vector<std::string> out;
    std::size_t pos = 0;
    while (pos < s.size()) {
        const std::size_t nl = s.find('\n', pos);
        if (nl == std::string::npos) { out.push_back(s.substr(pos)); break; }
        out.push_back(s.substr(pos, nl - pos));
        pos = nl + 1;
    }
    return out;
}

}  // namespace

struct Shadow::Impl {
    VigilRsEngine* engine = nullptr;
    std::uint64_t pushedConfig = 0;
    bool configPushed = false;
    std::uint64_t pushedMarksRevision = 0;
    bool marksPushed = false;
    std::uint64_t cppMarksRevision = 0;
    std::uint64_t cppMarksDigest = 0;
    bool cppMarksCached = false;
    std::uint64_t sweepCursor = 0;
    std::uint64_t frameIndex = 0;
    // The last frames, for a difference report (a ring: `ringNext` is the oldest once full).
    std::vector<WorldFrame> ring;
    std::size_t ringNext = 0;
    // Marshalling buffers, reused every frame.
    std::vector<VigilRsPlayerFrame> players;
    std::vector<VigilRsStr> chat;
    // Cost budget.
    std::deque<double> window;
    double windowSum = 0.0;
    double totalMicros = 0.0;
    std::string historyNote;

    ~Impl() {
        if (engine) vigil_rs_engine_free(engine);
    }

    std::uint64_t marksDigestOf(const Marks& m) {
        if (!cppMarksCached || cppMarksRevision != m.revision()) {
            cppMarksDigest = marksDigest(m);
            cppMarksRevision = m.revision();
            cppMarksCached = true;
        }
        return cppMarksDigest;
    }
};

Shadow::Shadow() : impl_(std::make_unique<Impl>()) {}
Shadow::~Shadow() = default;

bool Shadow::built() { return true; }

std::string Shadow::rustMessage() const {
    if (!impl_->engine) return {};
    std::string m(512, '\0');
    const std::size_t n = vigil_rs_engine_message(impl_->engine, reinterpret_cast<std::uint8_t*>(m.data()), m.size());
    m.resize(std::min(n, m.size()));
    return m;
}

void Shadow::halt(const std::string& reason) {
    status_.state = ShadowState::Stopped;
    status_.reason = reason;
    log::writef("runtime", "engine shadow stopped: %s", reason.c_str());
}

bool Shadow::ok(int st, const char* what) {
    if (st == VIGIL_RS_OK) return true;
    const std::string msg = rustMessage();
    if (st == VIGIL_RS_PANICKED || st == VIGIL_RS_POISONED) {
        halt(std::string("the Rust engine panicked in ") + what + " (caught; the game is unaffected): " + msg);
    } else {
        halt(std::string("the Rust engine refused ") + what + ": " + msg);
    }
    return false;
}

void Shadow::disable(const std::string& why) {
    status_ = ShadowStatus{};
    status_.state = ShadowState::Off;
    status_.reason = why;
}

bool Shadow::start(const Engine& cpp, const std::string* historyBytes) {
    status_ = ShadowStatus{};
    status_.abi = vigil_rs_abi_version();
    const VigilRsStr info = vigil_rs_build_info();
    status_.buildInfo.assign(reinterpret_cast<const char*>(info.ptr), info.len);
    if (status_.abi != VIGIL_RS_ABI_VERSION) {
        halt("C ABI version " + std::to_string(status_.abi) + ", this build expects " + std::to_string(VIGIL_RS_ABI_VERSION));
        return false;
    }
    if (vigil_rs_layout_digest() != localLayoutDigest()) {
        halt("the C and Rust declarations of the boundary structs differ (layout digest)");
        return false;
    }
    if (vigil_rs_panic_unwinds() != 1) {
        halt("the Rust library was built with panic = \"abort\"; a panic could not be caught");
        return false;
    }
    Impl& m = *impl_;
    if (m.engine) { vigil_rs_engine_free(m.engine); m.engine = nullptr; }
    status_.state = ShadowState::Running;   // ok() below may stop it again
    if (!ok(vigil_rs_engine_new(&m.engine), "engine creation") || !m.engine) return false;
    const std::string schema = schemaToJson(cpp.schema(), 2);
    if (!ok(vigil_rs_engine_check_schema(m.engine, str(schema)), "the engine schema")) return false;
    const std::string history = historyBytes ? *historyBytes : std::string();
    if (!ok(vigil_rs_engine_load_history(m.engine, str(history), b(historyBytes != nullptr)), "the history")) return false;
    m.historyNote = historyBytes ? std::to_string(historyBytes->size()) + " bytes" : "no file";
    m.configPushed = m.marksPushed = m.cppMarksCached = false;
    m.ring.assign(std::max<std::size_t>(options_.frameRing, 1), WorldFrame{});
    m.ringNext = 0;
    m.sweepCursor = m.frameIndex = 0;
    m.window.clear();
    m.windowSum = m.totalMicros = 0.0;
    sync(cpp);   // configuration and marks
    if (!comparing()) return false;
    log::writef("runtime", "engine shadow running (%s)", status_.buildInfo.c_str());
    return true;
}

void Shadow::beforeFrame(const Engine& cpp) { sync(cpp); }

void Shadow::sync(const Engine& cpp) {
    if (!comparing()) return;
    Impl& m = *impl_;
    const std::uint64_t cfg = configDigest(cpp.config());
    if (!m.configPushed || cfg != m.pushedConfig) {
        const std::string doc = configToJson(cpp.config(), -1);
        if (!ok(vigil_rs_engine_set_config(m.engine, str(doc)), "a configuration document")) return;
        m.pushedConfig = cfg;
        m.configPushed = true;
        std::uint64_t theirs = 0;
        if (!ok(vigil_rs_engine_digest(m.engine, VIGIL_RS_DIGEST_CONFIG, 0, &theirs), "a digest")) return;
        if (theirs != cfg) { difference(cpp, "configuration (after a change)"); return; }
    }
    if (!m.marksPushed || cpp.marks().revision() != m.pushedMarksRevision) {
        const std::string doc = marksDocument(cpp.marks());
        if (!ok(vigil_rs_engine_set_marks(m.engine, str(doc)), "a marks document")) return;
        m.pushedMarksRevision = cpp.marks().revision();
        m.marksPushed = true;
        std::uint64_t theirs = 0;
        if (!ok(vigil_rs_engine_digest(m.engine, VIGIL_RS_DIGEST_MARKS, 0, &theirs), "a digest")) return;
        if (theirs != m.marksDigestOf(cpp.marks())) { difference(cpp, "marks (after a change)"); return; }
    }
}

void Shadow::resetSession(const Engine& cpp, double nowMs) {
    sync(cpp);
    if (!comparing()) return;
    if (!ok(vigil_rs_engine_reset_session(impl_->engine, nowMs), "a session reset")) return;
    compareState(cpp, "after a session reset", false);
}

void Shadow::worldChanged(const Engine& cpp) {
    sync(cpp);
    if (!comparing()) return;
    if (!ok(vigil_rs_engine_world_changed(impl_->engine), "a world change")) return;
    compareState(cpp, "after a world change", false);
}

void Shadow::afterFrame(const Engine& cpp, const WorldFrame& f) {
    if (!comparing()) return;
    Impl& m = *impl_;
    const auto t0 = std::chrono::steady_clock::now();
    m.ring[m.ringNext] = f;
    m.ringNext = (m.ringNext + 1) % m.ring.size();
    ++m.frameIndex;

    m.players.resize(f.players.size());
    for (std::size_t i = 0; i < f.players.size(); ++i) {
        const PlayerFrame& p = f.players[i];
        VigilRsPlayerFrame& o = m.players[i];
        o.entity_id = p.entityId;
        o.held_item = p.heldItem;
        o.swing_progress = p.swingProgress;
        o.hurt_time = p.hurtTime;
        o.potion_speed = p.potions.speed;
        o.potion_slowness = p.potions.slowness;
        o.potion_jump_boost = p.potions.jumpBoost;
        o.potion_count = p.potions.count;
        o.block_below = p.blockBelow;
        o.block_above_head = p.blockAboveHead;
        o.ping_ms = p.pingMs;
        o.yaw = p.yaw;
        o.pitch = p.pitch;
        o.health = p.health;
        o.pos[0] = p.pos.x;
        o.pos[1] = p.pos.y;
        o.pos[2] = p.pos.z;
        o.move_speed_attribute = p.moveSpeedAttribute;
        o.uuid = str(p.uuid);
        o.name = str(p.name);
        o.is_local = b(p.isLocal);
        o.is_teammate = b(p.isTeammate);
        o.server_position = b(p.serverPosition);
        o.on_ground = b(p.onGround);
        o.sprinting = b(p.sprinting);
        o.sneaking = b(p.sneaking);
        o.using_item = b(p.usingItem);
        o.blocking = b(p.blocking);
        o.invisible = b(p.invisible);
        o.riding = b(p.riding);
        o.in_water = b(p.inWater);
        o.in_lava = b(p.inLava);
        o.on_ladder = b(p.onLadder);
        o.in_web = b(p.inWeb);
        o.dead = b(p.dead);
        o.swing_in_progress = b(p.swingInProgress);
        o.potions_known = b(p.potionsKnown);
        o.potion_particles = b(p.potionParticles);
        o.sprint_modifier = b(p.sprintModifier);
        o.wall_near = b(p.wallNear);
        o.wall_mask = p.wallMask;
        o.burning = b(p.burning);
        o.tab_known = b(p.tabKnown);
        o.tab_listed = b(p.tabListed);
    }
    m.chat.resize(f.chat.size());
    for (std::size_t i = 0; i < f.chat.size(); ++i) m.chat[i] = str(f.chat[i]);
    VigilRsFrame frame{};
    frame.tick = f.tick;
    frame.time_ms = f.timeMs;
    frame.skipped_ticks = f.skippedTicks;
    frame.context = static_cast<std::uint8_t>(f.context);
    frame.world_changed = b(f.worldChanged);
    frame.context_detail = str(f.contextDetail);
    frame.players = m.players.empty() ? nullptr : m.players.data();
    frame.player_count = m.players.size();
    frame.chat = m.chat.empty() ? nullptr : m.chat.data();
    frame.chat_count = m.chat.size();
    if (!ok(vigil_rs_engine_frame(m.engine, &frame), "a frame")) return;

    compareState(cpp, "after a frame", true);
    if (!comparing()) return;
    ++status_.frames;

    const double us = std::chrono::duration<double, std::micro>(std::chrono::steady_clock::now() - t0).count();
    m.totalMicros += us;
    status_.avgMicros = m.totalMicros / static_cast<double>(status_.frames);
    status_.peakMicros = std::max(status_.peakMicros, us);
    if (options_.budgetWindow > 0) {
        m.window.push_back(us);
        m.windowSum += us;
        if (m.window.size() > options_.budgetWindow) {
            m.windowSum -= m.window.front();
            m.window.pop_front();
        }
        if (m.window.size() == options_.budgetWindow && m.windowSum / static_cast<double>(options_.budgetWindow) > options_.budgetMicros) {
            char buf[160];
            std::snprintf(buf, sizeof(buf), "cost budget exceeded: %.2f ms per frame on average over %zu frames (budget %.2f ms)",
                          m.windowSum / static_cast<double>(options_.budgetWindow) / 1000.0, options_.budgetWindow, options_.budgetMicros / 1000.0);
            halt(buf);
        }
    }
}

void Shadow::compareState(const Engine& cpp, const char* where, bool sweep) {
    Impl& m = *impl_;
    std::uint64_t theirs = 0;
    if (!ok(vigil_rs_engine_digest(m.engine, VIGIL_RS_DIGEST_PULSE, 0, &theirs), "a digest")) return;
    if (theirs != pulseDigest(cpp)) { difference(cpp, std::string("pulse ") + where); return; }
    if (!ok(vigil_rs_engine_digest(m.engine, VIGIL_RS_DIGEST_MARKS, 0, &theirs), "a digest")) return;
    if (theirs != m.marksDigestOf(cpp.marks())) { difference(cpp, std::string("marks ") + where); return; }
    if (!sweep) return;
    const std::uint64_t slots = sweepSlots(cpp);
    if (!ok(vigil_rs_engine_digest(m.engine, VIGIL_RS_DIGEST_SWEEP_SLOTS, 0, &theirs), "a digest")) return;
    if (theirs != slots) { difference(cpp, "sweep slot count"); return; }
    const std::size_t period = std::max<std::size_t>(options_.sweepPeriod, 1);
    const std::uint64_t perFrame = std::max<std::uint64_t>(1, (slots + period - 1) / period);
    for (std::uint64_t k = 0; k < perFrame; ++k) {
        const std::uint64_t slot = m.sweepCursor % slots;
        ++m.sweepCursor;
        if (!ok(vigil_rs_engine_digest(m.engine, VIGIL_RS_DIGEST_SWEEP, slot, &theirs), "a digest")) return;
        if (theirs != sweepDigest(cpp, slot)) {
            difference(cpp, slot == 0 ? std::string("sweep slot 0 (alerts, combat, debug, filtered)")
                                      : "sweep slot " + std::to_string(slot) + " (record " + std::to_string(slot - 1) + ")");
            return;
        }
        ++status_.slotsCompared;
    }
}

void Shadow::difference(const Engine& cpp, const std::string& kind) {
    Impl& m = *impl_;
    status_.state = ShadowState::Different;
    status_.differences = 1;
    status_.differenceFrame = m.frameIndex;
    status_.differenceTick = static_cast<long long>(cpp.lastTick());
    status_.differenceKind = kind;
    status_.reason = "difference in the " + kind + " at frame " + std::to_string(m.frameIndex) + " (tick " +
                     std::to_string(status_.differenceTick) + ")";
    log::writef("runtime", "engine shadow: %s; comparison stopped", status_.reason.c_str());
    if (options_.reportDirectory.empty()) return;

    // The report: everything needed to classify the difference (RUST_PLAN §6.3).
    const std::string cppDump = engineDump(cpp);
    std::string rustDump;
    VigilRsBuffer buf{};
    if (vigil_rs_engine_dump(m.engine, &buf) == VIGIL_RS_OK && buf.ptr) rustDump.assign(reinterpret_cast<const char*>(buf.ptr), buf.len);
    vigil_rs_buffer_free(buf);
    const std::vector<std::string> a = splitLines(cppDump), bl = splitLines(rustDump);
    std::size_t first = 0;
    while (first < a.size() && first < bl.size() && a[first] == bl[first]) ++first;

    std::string r;
    auto line = [&r](const std::string& s) { r += s; r += '\n'; };
    line("Vigil engine shadow - difference report (P4_PLAN.md 3.4)");
    line("Contains player names: share it only with the developer. Classify per RUST_PLAN.md 6.3.");
    line("");
    line("version " + options_.version);
    line("rust " + status_.buildInfo + " · abi " + std::to_string(status_.abi));
    line("frame " + std::to_string(m.frameIndex) + " since the shadow started · tick " + std::to_string(status_.differenceTick));
    line("difference in the " + kind);
    line("history file at start: " + m.historyNote);
    line("");
    line("== first differing line of the full states: line " + std::to_string(first + 1));
    line("C++ : " + (first < a.size() ? a[first] : std::string("<end>")));
    line("Rust: " + (first < bl.size() ? bl[first] : std::string("<end>")));
    if (first == a.size() && first == bl.size()) {
        line("(the full states are identical: the difference is in a field only the digests compare -");
        line(" the history fields prior*, combat details, or the marks - or in the digests themselves)");
    }
    line("== context (C++)");
    for (std::size_t i = first >= 5 ? first - 5 : 0; i < a.size() && i < first + 6; ++i) line("  " + a[i]);
    line("== context (Rust)");
    for (std::size_t i = first >= 5 ? first - 5 : 0; i < bl.size() && i < first + 6; ++i) line("  " + bl[i]);
    line("== configuration");
    line(configToJson(cpp.config(), 2));
    line("== marks (C++)");
    line(marksDocument(cpp.marks()));
    line("== last frames (vigil-trace format 1; context only - a full replay needs the session's trace)");
    {
        TraceHeader h;
        h.vigil = options_.version;
        h.build = "shadow difference report";
        h.note = "last frames before the difference";
        line(traceHeaderLine(h));
        const std::size_t n = std::min<std::size_t>(m.ring.size(), static_cast<std::size_t>(m.frameIndex));
        for (std::size_t k = 0; k < n; ++k) {
            const std::size_t at = (m.ringNext + m.ring.size() - n + k) % m.ring.size();
            line(traceFrameLine(m.ring[at]));
        }
    }
    line("== C++ full state");
    r += cppDump;
    line("== Rust full state");
    r += rustDump;

    std::error_code ec;
    const std::filesystem::path dir(options_.reportDirectory);
    std::filesystem::create_directories(dir, ec);
    std::filesystem::path file = dir / ("difference-" + localStamp() + ".txt");
    for (int n = 2; std::filesystem::exists(file, ec) && n < 100; ++n) file = dir / ("difference-" + localStamp() + "-" + std::to_string(n) + ".txt");
    std::ofstream out(file, std::ios::binary | std::ios::trunc);
    out << r;
    if (out) {
        status_.reportPath = file.string();
        log::writef("runtime", "engine shadow: difference report %s", file.filename().string().c_str());
    }
}

void Shadow::stop() {
    if (status_.state == ShadowState::Running) {
        log::writef("runtime", "engine shadow stopped with the game: %llu frames compared, no differences",
                    static_cast<unsigned long long>(status_.frames));
    }
    if (impl_->engine) {
        vigil_rs_engine_free(impl_->engine);
        impl_->engine = nullptr;
    }
    if (status_.state == ShadowState::Running) {
        status_.state = ShadowState::Stopped;
        status_.reason = "the game is closing";
    }
}

#else  // built without the Rust engine

struct Shadow::Impl {};

Shadow::Shadow() : impl_(std::make_unique<Impl>()) { status_.state = ShadowState::NotBuilt; status_.reason = "not in this build"; }
Shadow::~Shadow() = default;
bool Shadow::built() { return false; }
bool Shadow::start(const Engine&, const std::string*) { return false; }
void Shadow::disable(const std::string&) {}
void Shadow::resetSession(const Engine&, double) {}
void Shadow::worldChanged(const Engine&) {}
void Shadow::beforeFrame(const Engine&) {}
void Shadow::afterFrame(const Engine&, const WorldFrame&) {}
void Shadow::stop() {}
void Shadow::difference(const Engine&, const std::string&) {}
void Shadow::halt(const std::string&) {}
bool Shadow::ok(int, const char*) { return false; }
void Shadow::compareState(const Engine&, const char*, bool) {}
void Shadow::sync(const Engine&) {}
std::string Shadow::rustMessage() const { return {}; }

#endif

}  // namespace vigil::shadow
