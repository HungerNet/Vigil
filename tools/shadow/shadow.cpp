// VigilShadow — shadow mode, offline (RUST_PLAN.md P4, P4_PLAN.md V3, V4, V7).
//
// Runs the shadow host exactly as Vigil.dll builds it (src/shadow/shadow.cpp + vigil_rs.lib through
// the C ABI) beside the C++ engine, with the host calls game/runtime.cpp makes, over recorded and
// generated sessions:
//
//   VigilShadow --trace <file.vtrace> [--marks <marks.json>] [--config <engine-config.json>]
//               [--history <players.json>]
//         a recorded trace (the golden trace in CI), optionally from a live session's start state
//         (a difference report holds the configuration and marks; mid-session changes of settings
//         or marks are not in a trace, so a live difference that needs them may not reproduce)
//   VigilShadow --corpus                     the scenario corpus (tests/corpus.h), defaults
//   VigilShadow --generated [--count N] [--seed S]
//         N generated scenarios (tests/generator.h) with their configuration changes and marks, a
//         history file, and live-like host events drawn from a generator of their own: the user's
//         marks actions between frames (watch, confirm, exempt, notes, remove, add by name), world
//         changes reported directly as well as in the next frame, and session resets
//   VigilShadow --sensitivity                faults the shadow must see: the Rust engine is handed a
//         different frame (one ulp of a position, a flipped flag, a shifted time, a repeated frame),
//         or the C++ engine alone gets a configuration change, a marks change, a world change or a
//         session reset; every one must be reported, with a difference report
//   VigilShadow --bench [--count N]          the shadow's cost per frame beside the C++ engine's
//   VigilShadow --all [--count N] [--trace <file>]    trace (if given), corpus, generated, sensitivity
//   common: --work <dir> (marks, history and difference reports; default ./shadow-work)
//
// Exit 0: no difference where none was injected and every injected one seen · 1 otherwise · 2 usage.

#include "../../src/core/json.h"
#include "../../src/core/log.h"
#include "../../src/detection/trace.h"
#include "../../src/shadow/digest.h"
#include "../../src/shadow/dump.h"
#include "../../src/shadow/host.h"
#include "../../src/shadow/shadow.h"
#include "../../src/shadow/view.h"
#include "../../tests/corpus.h"
#include "../../tests/generator.h"

#include <algorithm>
#include <cctype>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <functional>
#include <random>
#include <string>
#include <vector>

using namespace vigil;
using namespace vigil::detection;
using vigil::shadow::Shadow;
using vigil::shadow::ShadowOptions;
using vigil::shadow::ShadowState;
using vigil::shadow::ShadowStatus;

namespace fs = std::filesystem;

namespace {

fs::path g_work = "shadow-work";

bool writeText(const fs::path& p, const std::string& text) {
    std::error_code ec;
    fs::create_directories(p.parent_path(), ec);
    std::ofstream out(p, std::ios::binary | std::ios::trunc);
    return static_cast<bool>(out << text);
}

// ── Host events (what the DLL's runtime does between frames) ────────────────────────────────

enum class EventKind { WorldChange, Reset, Marks };

struct Event {
    std::size_t frame = 0;
    EventKind kind = EventKind::Marks;
    int action = 0;          // marks: which operation
    std::string key, name;   // marks: whom
};

// The ways a session can be disturbed on one side only (--sensitivity).
enum class Fault {
    None,
    PositionUlp,      // the Rust engine sees every player's x one ulp higher (from the fault frame on)
    FlagFlip,         // … every player's onGround flipped (from the fault frame on)
    TimeShift,        // … the frame 1 ms later
    RepeatedFrame,    // … the previous frame again
    CppConfig,        // the C++ engine alone runs one frame with monitoring switched off
    CppMarks,         // the C++ engine alone sees a player exempted for one frame
    CppWorldChange,   // the C++ engine alone is told the world changed
    CppReset,         // the C++ engine alone resets its session
};

const char* faultName(Fault f) {
    switch (f) {
        case Fault::PositionUlp: return "positions +1 ulp from then on (Rust frames)";
        case Fault::FlagFlip: return "onGround flipped from then on (Rust frames)";
        case Fault::TimeShift: return "time +1 ms (Rust frame)";
        case Fault::RepeatedFrame: return "previous frame repeated (Rust frame)";
        case Fault::CppConfig: return "monitoring off for one frame (C++ configuration)";
        case Fault::CppMarks: return "player exempted (C++ marks)";
        case Fault::CppWorldChange: return "world change (C++ only)";
        case Fault::CppReset: return "session reset (C++ only)";
        default: return "none";
    }
}

struct Session {
    std::string name;
    std::vector<WorldFrame> frames;
    std::vector<std::pair<long long, EngineConfig>> configs;
    std::string marks;                 // marks file ("" = none)
    bool hasHistory = false;
    std::string history;               // history file bytes
    std::vector<Event> events;
    Fault fault = Fault::None;
    std::size_t faultFrame = 0;
};

struct Result {
    ShadowStatus status;
    std::size_t frames = 0;
    std::size_t marksActions = 0, worldChanges = 0, resets = 0;
    std::vector<double> shadowMicros;  // per frame (bench)
    double cppMicros = 0.0;
};

void applyMarks(Engine& e, const Event& ev) {
    Marks& m = e.marks();
    switch (ev.action % 9) {
        case 0: m.setWatch(ev.key, ev.name, true); break;
        case 1: m.setWatch(ev.key, ev.name, false); break;
        case 2: m.confirm(ev.key, ev.name, {"Reach", "KillAura"}, 55.5f); break;
        case 3: m.unconfirm(ev.key); break;
        case 4: m.setExempt(ev.key, ev.name, true); break;
        case 5: m.setExempt(ev.key, ev.name, false); break;
        case 6: m.setNote(ev.key, "seen in " + ev.name + "'s party"); break;
        case 7: m.remove(ev.key); break;
        default: m.addByName(ev.name, ev.action % 2 ? MarkKind::Watch : MarkKind::Exempt); break;
    }
}

// One session through the C++ engine and the shadow, as Runtime::initialize / pump do it.
Result runSession(const Session& s, bool timing, const std::string& reportTag) {
    Result res;
    const fs::path work = g_work / "sessions" / s.name;
    std::error_code ec;
    fs::remove_all(work, ec);
    fs::create_directories(work, ec);

    Engine e;
    e.initialize();
    std::size_t next = 0;
    while (next < s.configs.size() && s.configs[next].first < 0) e.setConfig(s.configs[next++].second);
    if (!s.marks.empty()) writeText(work / "marks.json", s.marks);
    if (s.hasHistory) writeText(work / "players.json", s.history);
    e.setHistoryPath((work / "players.json").string());
    e.setMarksPath((work / "marks.json").string());

    Shadow sh;
    ShadowOptions o;
    o.reportDirectory = (g_work / "reports" / reportTag).string();
    o.version = "VigilShadow";
    o.budgetWindow = 0;   // no cost budget offline (a loaded CI machine must not stop the run)
    sh.configure(o);
    sh.start(e, s.hasHistory ? &s.history : nullptr);
    if (s.frames.empty()) { res.status = sh.status(); return res; }
    e.resetSession(s.frames.front().timeMs);
    sh.resetSession(e, s.frames.front().timeMs);

    std::size_t ev = 0;
    const WorldFrame* previous = nullptr;
    for (std::size_t f = 0; f < s.frames.size(); ++f) {
        WorldFrame frame = s.frames[f];
        // Top of the pump: settings → engine.
        while (next < s.configs.size() && s.configs[next].first == static_cast<long long>(f)) e.setConfig(s.configs[next++].second);
        for (; ev < s.events.size() && s.events[ev].frame == f; ++ev) {
            const Event& x = s.events[ev];
            if (x.kind == EventKind::WorldChange) {
                e.onWorldChanged();
                sh.worldChanged(e);
                frame.worldChanged = true;   // the runtime also carries it on the next frame
                ++res.worldChanges;
            } else if (x.kind == EventKind::Reset) {
                e.resetSession(frame.timeMs);
                sh.resetSession(e, frame.timeMs);
                ++res.resets;
            } else {
                applyMarks(e, x);   // the UI, between pumps
                ++res.marksActions;
            }
        }
        const bool faultNow = s.fault != Fault::None && f == s.faultFrame;
        EngineConfig restore = e.config();
        const auto t0 = std::chrono::steady_clock::now();
        sh.beforeFrame(e);
        const auto t1 = std::chrono::steady_clock::now();
        // Faults on the C++ side: applied after the shadow synchronized, so only C++ sees them.
        if (faultNow && s.fault == Fault::CppConfig) {
            EngineConfig c = e.config();
            c.set(e.schema().find("general.monitoring"), 0.0);
            e.setConfig(c);
        }
        if (faultNow && s.fault == Fault::CppMarks && !frame.players.empty()) {
            const PlayerFrame& p = frame.players.back();
            e.marks().setExempt(p.uuid.empty() ? "name:" + p.name : p.uuid, p.name, true);
        }
        if (faultNow && s.fault == Fault::CppWorldChange) e.onWorldChanged();
        if (faultNow && s.fault == Fault::CppReset) e.resetSession(frame.timeMs);
        e.onFrame(frame);
        const auto t2 = std::chrono::steady_clock::now();
        if (faultNow && s.fault == Fault::CppConfig) e.setConfig(restore);
        // Faults on the Rust side. Position and flag faults persist from the fault frame on, for every
        // player: a difference that never reaches the engine's outputs is not a behavioral difference
        // and is not reported (the comparison is over outputs, as P3's), so the fault must be one that
        // can reach them.
        WorldFrame rustFrame;
        const WorldFrame* forRust = &frame;
        const bool persistent = s.fault == Fault::PositionUlp || s.fault == Fault::FlagFlip;
        if ((persistent && f >= s.faultFrame) || (faultNow && s.fault == Fault::TimeShift)) {
            rustFrame = frame;
            for (PlayerFrame& p : rustFrame.players) {
                if (s.fault == Fault::PositionUlp) p.pos.x = std::nextafter(p.pos.x, 1e300);
                if (s.fault == Fault::FlagFlip) p.onGround = !p.onGround;
            }
            if (s.fault == Fault::TimeShift) rustFrame.timeMs += 1.0;
            forRust = &rustFrame;
        }
        if (faultNow && s.fault == Fault::RepeatedFrame && previous) forRust = previous;
        sh.afterFrame(e, *forRust);
        const auto t3 = std::chrono::steady_clock::now();
        if (timing) {
            res.cppMicros += std::chrono::duration<double, std::micro>(t2 - t1).count();
            res.shadowMicros.push_back(std::chrono::duration<double, std::micro>((t1 - t0) + (t3 - t2)).count());
        }
        previous = &s.frames[f];
        ++res.frames;
        if (!sh.comparing() && s.fault == Fault::None) break;
    }
    sh.stop();
    res.status = sh.status();
    if (res.status.state == ShadowState::Stopped && res.status.reason == "the game is closing") res.status.state = ShadowState::Running;
    return res;
}

// ── Inputs ───────────────────────────────────────────────────────────────────────────────────

std::vector<std::string> keysOf(const std::vector<WorldFrame>& frames, std::vector<std::string>* names) {
    std::vector<std::string> keys;
    for (const WorldFrame& f : frames) {
        for (const PlayerFrame& p : f.players) {
            const std::string k = p.uuid.empty() ? "name:" + p.name : p.uuid;
            if (std::find(keys.begin(), keys.end(), k) == keys.end()) {
                keys.push_back(k);
                if (names) names->push_back(p.name);
            }
        }
    }
    return keys;
}

// A history file for these players (or a broken one), from its own generator.
std::string historyFor(std::mt19937_64& r, const std::vector<std::string>& keys, bool& present) {
    present = r() % 5 != 0;
    if (!present) return {};
    if (r() % 10 == 0) return "{ broken";
    json::Value root = json::Value::object();
    root["format"] = json::Value(1);
    json::Value& players = root["players"];
    players = json::Value::object();
    const double counts[] = {0, 1, 3, 17, 2147483647.0, -4, 2.75};
    for (std::size_t k = 0; k < keys.size(); ++k) {
        if (r() % 3 == 0) continue;
        json::Value e = json::Value::object();
        e["name"] = json::Value("Prior" + std::to_string(k));
        e["sessions"] = json::Value(counts[r() % 7]);
        e["detections"] = json::Value(counts[r() % 7]);
        e["peak"] = json::Value(static_cast<double>(r() % 10001) / 100.0);
        e["lastSeen"] = json::Value(1700000000000.0 + static_cast<double>(r() % 100000000));
        players[keys[k]] = e;
    }
    return json::write(root, 1);
}

std::vector<Event> eventsFor(std::mt19937_64& r, const std::vector<WorldFrame>& frames) {
    std::vector<Event> out;
    if (frames.size() < 4) return out;
    std::vector<std::string> names;
    const std::vector<std::string> keys = keysOf(frames, &names);
    auto at = [&] { return static_cast<std::size_t>(1 + r() % (frames.size() - 1)); };
    if (r() % 10 < 3) out.push_back({at(), EventKind::WorldChange, 0, {}, {}});
    if (r() % 10 < 2) out.push_back({at(), EventKind::Reset, 0, {}, {}});
    if (!keys.empty() && r() % 10 < 7) {
        const int n = 1 + static_cast<int>(r() % 5);
        for (int k = 0; k < n; ++k) {
            const std::size_t who = r() % keys.size();
            Event e{at(), EventKind::Marks, static_cast<int>(r() % 18), keys[who], names[who]};
            if (e.action % 9 == 8 && r() % 2) e.name = "Unseen" + std::to_string(r() % 50);   // added by name, never seen
            out.push_back(e);
        }
    }
    std::stable_sort(out.begin(), out.end(), [](const Event& a, const Event& b) { return a.frame < b.frame; });
    return out;
}

Session generatedSession(std::uint64_t seed, int i, const std::shared_ptr<const ConfigSchema>& schema) {
    auto sc = vigil::test::generatedScenario(seed, i, schema);
    Session s;
    s.name = sc.name;
    s.frames = std::move(sc.frames);
    s.configs = std::move(sc.configs);
    s.marks = sc.marks;
    std::mt19937_64 r(seed * 0x2545F4914F6CDD1Dull + static_cast<std::uint64_t>(i) * 0x9E3779B97F4A7C15ull + 11);
    s.history = historyFor(r, keysOf(s.frames, nullptr), s.hasHistory);
    s.events = eventsFor(r, s.frames);
    return s;
}

// ── Modes ────────────────────────────────────────────────────────────────────────────────────

std::string describe(const ShadowStatus& st) {
    switch (st.state) {
        case ShadowState::Running: return "no differences";
        case ShadowState::Different: return "DIFFERENCE: " + st.reason + (st.reportPath.empty() ? "" : " -> " + st.reportPath);
        case ShadowState::Stopped: return "STOPPED: " + st.reason;
        case ShadowState::NotBuilt: return "NOT BUILT: this binary has no Rust engine";
        default: return "OFF: " + st.reason;
    }
}

struct Totals {
    int sessions = 0, failed = 0;
    std::size_t frames = 0, slots = 0, marksActions = 0, worldChanges = 0, resets = 0;
    void add(const Result& r) {
        ++sessions;
        frames += r.frames;
        slots += r.status.slotsCompared;
        marksActions += r.marksActions;
        worldChanges += r.worldChanges;
        resets += r.resets;
        if (r.status.state != ShadowState::Running) ++failed;
    }
};

// Optional start state for --trace (a live session's, e.g. from a difference report's sections).
std::string g_marksFile, g_configFile, g_historyFile;

bool readFile(const std::string& path, std::string& out) {
    std::ifstream in(path, std::ios::binary);
    if (!in) return false;
    out.assign(std::istreambuf_iterator<char>(in), std::istreambuf_iterator<char>());
    return true;
}

int runTrace(const std::string& path) {
    TraceHeader h;
    Session s;
    std::string error;
    if (!readTrace(path, h, s.frames, error)) { std::printf("cannot read %s: %s\n", path.c_str(), error.c_str()); return 2; }
    s.name = fs::path(path).stem().string();
    if (!g_marksFile.empty() && !readFile(g_marksFile, s.marks)) { std::printf("cannot read %s\n", g_marksFile.c_str()); return 2; }
    if (!g_historyFile.empty()) {
        if (!readFile(g_historyFile, s.history)) { std::printf("cannot read %s\n", g_historyFile.c_str()); return 2; }
        s.hasHistory = true;
    }
    if (!g_configFile.empty()) {
        Engine probe;
        probe.initialize();
        std::string doc;
        EngineConfig c(probe.schemaPtr());
        if (!readFile(g_configFile, doc) || !configFromJson(doc, probe.schemaPtr(), c, error)) {
            std::printf("cannot use %s as an engine configuration: %s\n", g_configFile.c_str(), error.c_str());
            return 2;
        }
        s.configs.push_back({-1, c});
    }
    const Result r = runSession(s, false, "trace");
    std::printf("trace %s: %zu frames, %llu sweep slots compared: %s\n", s.name.c_str(), r.frames,
                static_cast<unsigned long long>(r.status.slotsCompared), describe(r.status).c_str());
    return r.status.state == ShadowState::Running && r.frames == s.frames.size() ? 0 : 1;
}

int runCorpus() {
    Totals t;
    for (const auto& sc : vigil::test::scenarioCorpus()) {
        Session s;
        s.name = "corpus-" + sc.name;
        s.frames = sc.frames;
        const Result r = runSession(s, false, "corpus");
        t.add(r);
        if (r.status.state != ShadowState::Running) std::printf("corpus %s: %s\n", sc.name.c_str(), describe(r.status).c_str());
    }
    std::printf("corpus: %d scenarios, %zu frames, %zu sweep slots compared: %s\n", t.sessions, t.frames, t.slots,
                t.failed ? "DIFFERENCES" : "no differences");
    return t.failed ? 1 : 0;
}

int runGenerated(int count, std::uint64_t seed) {
    Engine probe;
    probe.initialize();
    Totals t;
    for (int i = 0; i < count; ++i) {
        const Session s = generatedSession(seed, i, probe.schemaPtr());
        const Result r = runSession(s, false, "generated");
        t.add(r);
        if (r.status.state != ShadowState::Running) {
            std::printf("generated %s: %s\n", s.name.c_str(), describe(r.status).c_str());
            if (t.failed >= 5) break;
        }
        if ((i + 1) % 250 == 0) std::printf("  %d/%d scenarios\n", i + 1, count);
    }
    std::printf("generated: %d scenarios (seed %llu), %zu frames, %zu sweep slots compared; host events: %zu marks actions, "
                "%zu world changes, %zu session resets: %s\n",
                t.sessions, static_cast<unsigned long long>(seed), t.frames, t.slots, t.marksActions, t.worldChanges, t.resets,
                t.failed ? "DIFFERENCES" : "no differences");
    return t.failed ? 1 : 0;
}

int runSensitivity(const std::string& tracePath) {
    // The base session: the golden trace when given (players recorded and judged from early on),
    // else the corpus' duels.
    Session base;
    if (!tracePath.empty()) {
        TraceHeader h;
        std::string error;
        if (!readTrace(tracePath, h, base.frames, error)) { std::printf("cannot read %s: %s\n", tracePath.c_str(), error.c_str()); return 2; }
        base.name = "sensitivity-" + fs::path(tracePath).stem().string();
    } else {
        for (const auto& sc : vigil::test::scenarioCorpus()) {
            if (sc.name == "duels") { base.frames = sc.frames; base.name = "sensitivity-duels"; }
        }
    }
    if (base.frames.size() < 10) { std::printf("sensitivity: no base session\n"); return 2; }
    const Result clean = runSession(base, false, "sensitivity-clean");
    std::printf("sensitivity base %s (%zu frames): %s\n", base.name.c_str(), clean.frames, describe(clean.status).c_str());
    int missed = clean.status.state == ShadowState::Running ? 0 : 1;
    // Late enough that players are recorded and judged, early enough to leave frames after it.
    const std::size_t at = base.frames.size() / 3;
    for (Fault f : {Fault::PositionUlp, Fault::FlagFlip, Fault::TimeShift, Fault::RepeatedFrame, Fault::CppConfig, Fault::CppMarks,
                    Fault::CppWorldChange, Fault::CppReset}) {
        Session s = base;
        s.fault = f;
        s.faultFrame = at;
        const Result r = runSession(s, false, "sensitivity");
        const bool seen = r.status.state == ShadowState::Different;
        bool reportOk = false;
        if (seen && !r.status.reportPath.empty()) {
            std::ifstream in(r.status.reportPath, std::ios::binary);
            const std::string text((std::istreambuf_iterator<char>(in)), std::istreambuf_iterator<char>());
            reportOk = text.find("== C++ full state") != std::string::npos && text.find("== Rust full state") != std::string::npos &&
                       text.find("== last frames") != std::string::npos;
        }
        if (seen) {
            std::printf("  %-48s seen at frame %llu (fault at %zu, +%lld) in the %s%s\n", faultName(f),
                        static_cast<unsigned long long>(r.status.differenceFrame), at + 1,
                        static_cast<long long>(r.status.differenceFrame) - static_cast<long long>(at + 1), r.status.differenceKind.c_str(),
                        reportOk ? "; report complete" : "; REPORT MISSING OR INCOMPLETE");
        } else {
            std::printf("  %-48s NOT SEEN (%s)\n", faultName(f), describe(r.status).c_str());
        }
        if (!seen || !reportOk) ++missed;
    }
    std::printf("sensitivity: %s\n", missed ? "FAILED" : "every injected difference seen and reported");
    return missed ? 1 : 0;
}

double percentile(std::vector<double> v, double p) {
    if (v.empty()) return 0.0;
    std::sort(v.begin(), v.end());
    const std::size_t i = std::min(v.size() - 1, static_cast<std::size_t>(p * static_cast<double>(v.size() - 1) + 0.5));
    return v[i];
}

int runBench(int count, std::uint64_t seed) {
    Engine probe;
    probe.initialize();
    std::vector<double> all;
    double cpp = 0.0;
    std::size_t frames = 0;
    for (int i = 0; i < count; ++i) {
        const Session s = generatedSession(seed, i, probe.schemaPtr());
        const Result r = runSession(s, true, "bench");
        all.insert(all.end(), r.shadowMicros.begin(), r.shadowMicros.end());
        cpp += r.cppMicros;
        frames += r.frames;
    }
    double sum = 0.0;
    for (double v : all) sum += v;
    const double avg = all.empty() ? 0.0 : sum / static_cast<double>(all.size());
    std::printf("bench: %d generated scenarios, %zu frames\n", count, frames);
    std::printf("  C++ engine        avg %8.2f us/frame\n", frames ? cpp / static_cast<double>(frames) : 0.0);
    std::printf("  shadow (all work) avg %8.2f us/frame  p50 %.2f  p99 %.2f  max %.2f us\n", avg, percentile(all, 0.5), percentile(all, 0.99),
                percentile(all, 1.0));
    const bool within = avg <= 250.0 && percentile(all, 0.99) <= 1000.0;
    std::printf("  budget (P4_PLAN V7: avg <= 250 us, p99 <= 1000 us): %s\n", within ? "within" : "EXCEEDED");
    return within ? 0 : 1;
}

// ── P5: the engine host, the Rust engine driving (P5_PLAN.md V3-V7, V10) ─────────────────────
//
// The same sessions through shadow::EngineHost exactly as Vigil.dll runs it: the UI's engine (the
// view, or the C++ engine) is what host events and configuration changes act on, and the host does
// the rest. In Rust mode the host itself proves after every call that the view equals the Rust
// engine (here in every sweep slot: verifyEverySlot) and compares the standby; this harness adds
// what the digests do not cover (extras), the full state at the end in the parity format, the files
// (--sinks), the failover (--failover), injected faults (--transfer-sensitivity) and the cost.

struct HostSetup {
    bool rust = true;              // diagnostics.cppEngine off
    bool companion = true;         // diagnostics.engineShadow on
    bool strict = true;            // every sweep slot after every call
    fs::path dir;                  // the session's data folder (files, logs, reports)
    bool timing = false;
    bool files = true;             // false: no data folder (the engines' compute alone, --host-bench)
    // Fault injection: before frame f (host events already applied).
    std::function<void(shadow::EngineHost&, std::size_t)> beforeFrame;
    // Per-frame observation after the frame (reference digests, failover checks).
    std::function<void(shadow::EngineHost&, std::size_t)> afterFrame;
};

struct HostRun {
    shadow::HostStatus status;
    std::size_t frames = 0, marksActions = 0, worldChanges = 0, resets = 0;
    std::string problem;                 // the first disagreement this harness found itself
    std::vector<double> frameMicros;     // host.frame per frame (timing)
    std::string finalDump;               // the UI engine's full state at the end (parity format)
};

shadow::HostFiles filesIn(const fs::path& dir) {
    shadow::HostFiles f;
    f.historyPath = (dir / "history" / "players.json").string();
    f.marksPath = (dir / "history" / "marks.json").string();
    f.journalDirectory = (dir / "sessions").string();
    return f;
}

HostRun runHost(const Session& s, const HostSetup& h) {
    HostRun res;
    std::error_code ec;
    fs::remove_all(h.dir, ec);
    fs::create_directories(h.dir / "history", ec);
    if (!s.marks.empty()) writeText(h.dir / "history" / "marks.json", s.marks);
    if (s.hasHistory) writeText(h.dir / "history" / "players.json", s.history);
    log::init(h.files ? (h.dir / "logs").string() : std::string());

    shadow::EngineHost host;
    host.initialize();
    std::size_t next = 0;
    std::vector<const EngineConfig*> initial;
    while (next < s.configs.size() && s.configs[next].first < 0) initial.push_back(&s.configs[next++].second);
    shadow::HostOptions o;
    o.cppEngine = !h.rust;
    o.companion = h.companion;
    o.reportDirectory = (h.dir / "reports").string();
    o.version = "VigilShadow";
    o.budgetWindow = 0;   // no cost budget offline
    o.verifyEverySlot = h.strict;
    if (s.frames.empty()) return res;
    host.start(h.files ? filesIn(h.dir) : shadow::HostFiles{}, o, [&](Engine& e) { for (const EngineConfig* c : initial) e.setConfig(*c); },
               s.frames.front().timeMs);

    std::size_t ev = 0;
    for (std::size_t f = 0; f < s.frames.size(); ++f) {
        WorldFrame frame = s.frames[f];
        // Top of the pump: settings -> the UI's engine (what SettingsSync does).
        while (next < s.configs.size() && s.configs[next].first == static_cast<long long>(f)) host.engine().setConfig(s.configs[next++].second);
        for (; ev < s.events.size() && s.events[ev].frame == f; ++ev) {
            const Event& x = s.events[ev];
            if (x.kind == EventKind::WorldChange) {
                host.worldChanged();
                frame.worldChanged = true;
                ++res.worldChanges;
            } else if (x.kind == EventKind::Reset) {
                host.resetSession(frame.timeMs);
                ++res.resets;
            } else {
                applyMarks(host.engine(), x);   // the UI, between pumps, on the engine it reads
                ++res.marksActions;
            }
        }
        if (h.beforeFrame) h.beforeFrame(host, f);
        const auto t0 = std::chrono::steady_clock::now();
        host.frame(frame);
        if (h.timing) res.frameMicros.push_back(std::chrono::duration<double, std::micro>(std::chrono::steady_clock::now() - t0).count());
        ++res.frames;
        if (h.afterFrame) h.afterFrame(host, f);
        // What the digests do not cover: the view against the standby, every frame.
        if (res.problem.empty() && host.mode() == shadow::EngineMode::Rust && host.standby() && h.strict) {
            const std::string d = EngineAccess::extrasDifference(host.engine(), *host.standby(), false);
            if (!d.empty()) res.problem = "frame " + std::to_string(f + 1) + ": view and standby differ in " + d;
        }
    }
    // The full state in the parity format: the view = the Rust engine's own dump (= the standby's).
    if (host.mode() == shadow::EngineMode::Rust && res.problem.empty()) {
        const std::string view = shadow::engineDump(host.engine());
        const std::string rust = host.rust().dump();
        if (view != rust) res.problem = "the view's full state differs from the Rust engine's at the end";
        else if (host.standby() && shadow::engineDump(*host.standby()) != view) res.problem = "the standby's full state differs from the Rust engine's at the end";
    }
    res.finalDump = shadow::engineDump(host.engine());
    host.shutdown();
    res.status = host.status();
    return res;
}

// A Rust-mode run is clean when the Rust engine drove throughout, the view never needed a repair,
// the standby agreed on every frame and the harness found nothing either.
std::string hostVerdict(const HostRun& r, bool companion) {
    const shadow::HostStatus& st = r.status;
    if (!r.problem.empty()) return "PROBLEM: " + r.problem;
    if (st.failedOver || st.mode != shadow::EngineMode::Rust) return "C++ TOOK OVER: " + st.reason;
    if (st.viewRepairs) return "VIEW REPAIRED " + std::to_string(st.viewRepairs) + "x: " + st.lastRepair;
    if (companion && !(st.parity.state == ShadowState::Stopped && st.parity.reason == "the game is closing")) {
        return "STANDBY: " + describe(st.parity);
    }
    return {};
}

int g_strictCount = 200;   // generated sessions compared in every sweep slot after every call (--strict-count)

int runPrimary(int count, std::uint64_t seed, const std::string& tracePath) {
    std::vector<Session> sessions;
    if (!tracePath.empty()) {
        TraceHeader th;
        Session s;
        std::string error;
        if (!readTrace(tracePath, th, s.frames, error)) { std::printf("cannot read %s: %s\n", tracePath.c_str(), error.c_str()); return 2; }
        s.name = "trace-" + fs::path(tracePath).stem().string();
        sessions.push_back(std::move(s));
    }
    for (const auto& sc : vigil::test::scenarioCorpus()) {
        Session s;
        s.name = "corpus-" + sc.name;
        s.frames = sc.frames;
        sessions.push_back(std::move(s));
    }
    Engine probe;
    probe.initialize();
    const std::size_t fixed = sessions.size();
    int failed = 0;
    std::size_t frames = 0, marks = 0, worlds = 0, resets = 0;
    std::uint64_t updates = 0, bytes = 0, checks = 0, slots = 0, standbySlots = 0;
    for (std::size_t i = 0; i < fixed + static_cast<std::size_t>(count); ++i) {
        const Session s = i < fixed ? sessions[i] : generatedSession(seed, static_cast<int>(i - fixed), probe.schemaPtr());
        HostSetup h;
        h.dir = g_work / "host" / "primary";
        h.strict = i < fixed + static_cast<std::size_t>(g_strictCount);
        const HostRun r = runHost(s, h);
        frames += r.frames;
        marks += r.marksActions;
        worlds += r.worldChanges;
        resets += r.resets;
        updates += r.status.viewUpdates;
        bytes += r.status.viewBytes;
        checks += r.status.viewChecks;
        slots += r.status.viewSlots;
        standbySlots += r.status.parity.slotsCompared;
        const std::string v = hostVerdict(r, true);
        if (!v.empty()) {
            std::printf("primary %s: %s\n", s.name.c_str(), v.c_str());
            if (++failed >= 5) break;
        }
        if (i >= fixed && (i - fixed + 1) % 250 == 0) std::printf("  %zu/%d generated sessions\n", i - fixed + 1, count);
    }
    std::printf("primary (Rust drives): %zu fixed + %d generated sessions (seed %llu; %d in every slot), %zu frames; host events: "
                "%zu marks actions, %zu world changes, %zu resets; view: %llu updates, %.1f MB, %llu checks, %llu slots verified; "
                "standby: %llu slots compared: %s\n",
                fixed, count, static_cast<unsigned long long>(seed), std::min(count, g_strictCount), frames, marks, worlds, resets,
                static_cast<unsigned long long>(updates), static_cast<double>(bytes) / (1024.0 * 1024.0), static_cast<unsigned long long>(checks),
                static_cast<unsigned long long>(slots), static_cast<unsigned long long>(standbySlots),
                failed ? "DIFFERENCES" : "the view = the Rust engine = the C++ standby on every call");
    return failed ? 1 : 0;
}

// ── Files: Rust mode writes what C++ mode writes (P5_PLAN.md V5) ─────────────────────────────

bool readText(const fs::path& p, std::string& out) {
    std::ifstream in(p, std::ios::binary);
    if (!in) return false;
    out.assign(std::istreambuf_iterator<char>(in), std::istreambuf_iterator<char>());
    return true;
}

// Numbers inside the runs' wall-clock window become NOW (VALIDATION.md §9: the same rule as the
// parity harness); everything else must be byte-identical.
std::string maskClock(const std::string& text, double lo, double hi) {
    std::string out;
    std::size_t i = 0;
    while (i < text.size()) {
        const char c = text[i];
        if ((c >= '0' && c <= '9') && (i == 0 || !(std::isalnum(static_cast<unsigned char>(text[i - 1])) || text[i - 1] == '.'))) {
            std::size_t j = i;
            while (j < text.size() && (std::isdigit(static_cast<unsigned char>(text[j])) || text[j] == '.' || text[j] == 'e' ||
                                       text[j] == 'E' || ((text[j] == '+' || text[j] == '-') && j > i && (text[j - 1] == 'e' || text[j - 1] == 'E')))) {
                ++j;
            }
            const double v = std::strtod(text.substr(i, j - i).c_str(), nullptr);
            out += (v >= lo && v <= hi) ? std::string("NOW") : text.substr(i, j - i);
            i = j;
            continue;
        }
        out += c;
        ++i;
    }
    return out;
}

// Every file the engine writes, masked: marks, history, journal files (in name order, names
// dropped — they are a wall-clock stamp), and the detections log without its timestamps.
std::string engineFiles(const fs::path& dir, double lo, double hi) {
    std::string out, t;
    if (readText(dir / "history" / "marks.json", t)) out += "== marks\n" + maskClock(t, lo, hi);
    if (readText(dir / "history" / "players.json", t)) out += "== history\n" + maskClock(t, lo, hi);
    std::vector<fs::path> journals;
    std::error_code ec;
    for (const auto& e : fs::directory_iterator(dir / "sessions", ec)) journals.push_back(e.path());
    std::sort(journals.begin(), journals.end());
    out += "== journal files " + std::to_string(journals.size()) + "\n";
    for (const fs::path& j : journals) {
        if (readText(j, t)) out += maskClock(t, lo, hi);
    }
    if (readText(dir / "logs" / "detections.log", t)) {
        out += "== detections log\n";
        std::size_t pos = 0;
        while (pos < t.size()) {
            std::size_t nl = t.find('\n', pos);
            if (nl == std::string::npos) nl = t.size();
            const std::string line = t.substr(pos, nl - pos);
            // "YYYY-MM-DD HH:MM:SS  message": the local-time prefix (21 characters) is the clock.
            out += (line.size() >= 21 && line[4] == '-' && line[10] == ' ' && line[19] == ' ') ? line.substr(21) : "MALFORMED " + line;
            out += '\n';
            pos = nl + 1;
        }
    }
    return out;
}

int runSinks(int count, std::uint64_t seed, const std::string& tracePath) {
    std::vector<Session> sessions;
    if (!tracePath.empty()) {
        TraceHeader th;
        Session s;
        std::string error;
        if (readTrace(tracePath, th, s.frames, error)) { s.name = "trace"; sessions.push_back(std::move(s)); }
    }
    for (const auto& sc : vigil::test::scenarioCorpus()) {
        Session s;
        s.name = "corpus-" + sc.name;
        s.frames = sc.frames;
        sessions.push_back(std::move(s));
    }
    Engine probe;
    probe.initialize();
    for (int i = 0; i < count; ++i) sessions.push_back(generatedSession(seed, i, probe.schemaPtr()));
    int failed = 0;
    std::size_t journals = 0, logBytes = 0;
    for (const Session& s : sessions) {
        const double lo = epochNowMs() - 1.0;
        HostSetup cpp;
        cpp.rust = false;
        cpp.companion = false;
        cpp.strict = false;
        cpp.dir = g_work / "host" / "sinks-cpp";
        const HostRun a = runHost(s, cpp);
        HostSetup rust;
        rust.strict = false;
        rust.dir = g_work / "host" / "sinks-rust";
        const HostRun b = runHost(s, rust);
        const double hi = epochNowMs() + 1.0;
        const std::string fa = engineFiles(cpp.dir, lo, hi), fb = engineFiles(rust.dir, lo, hi);
        std::string why = hostVerdict(b, true);
        if (why.empty() && a.finalDump != b.finalDump) why = "the final states differ";
        if (why.empty() && fa != fb) {
            std::size_t at = 0;
            while (at < fa.size() && at < fb.size() && fa[at] == fb[at]) ++at;
            const std::size_t from = at > 80 ? at - 80 : 0;
            why = "the files differ at byte " + std::to_string(at) + "\n   C++ : " + fa.substr(from, 160) + "\n   Rust: " + fb.substr(from, 160);
        }
        if (why.empty() && fa.find("MALFORMED") != std::string::npos) why = "a malformed log line";
        if (!why.empty()) {
            std::printf("sinks %s: %s\n", s.name.c_str(), why.c_str());
            if (++failed >= 5) break;
        }
        journals += std::count(fa.begin(), fa.end(), '\n') > 0 ? 1 : 0;
        logBytes += fb.size();
    }
    std::printf("sinks: %zu sessions through the host in C++ mode (the C++ engine writes) and in Rust mode with the standby "
                "(the Rust engine writes): marks, history, journal and detections log %s\n",
                sessions.size(), failed ? "DIFFER" : "identical (wall clock masked); one writer");
    (void)journals;
    (void)logBytes;
    return failed ? 1 : 0;
}

// ── Failover (P5_PLAN.md V7) ─────────────────────────────────────────────────────────────────

int runFailover(int count, std::uint64_t seed) {
    Engine probe;
    probe.initialize();
    int failed = 0, tested = 0, fresh = 0;
    for (int i = 0; i < count && failed < 5; ++i) {
        const Session s = generatedSession(seed, i, probe.schemaPtr());
        if (s.frames.size() < 40) continue;
        const std::size_t at = 10 + (static_cast<std::size_t>(i) * 7919u) % (s.frames.size() - 20);
        // The reference: the C++ engine alone, its pulse after every frame.
        std::vector<std::uint64_t> ref;
        HostSetup c;
        c.rust = false;
        c.companion = false;
        c.strict = false;
        c.dir = g_work / "host" / "failover-cpp";
        c.afterFrame = [&](shadow::EngineHost& h, std::size_t) { ref.push_back(shadow::pulseDigest(h.engine())); };
        const double lo = epochNowMs() - 1.0;
        const HostRun a = runHost(s, c);
        // Rust drives; at frame `at` the Rust engine panics inside its guard (the test entry).
        bool armed = false;
        std::string why;
        std::uint64_t generation = 0;
        HostSetup r;
        r.strict = false;
        r.dir = g_work / "host" / "failover-rust";
        r.beforeFrame = [&](shadow::EngineHost& h, std::size_t f) {
            if (f == at) {
                armed = true;
                generation = h.engineGeneration();
                h.afterRustCall = [&armed](shadow::RustEngine& rust) {
                    if (armed) { armed = false; rust.selftestPanic(); }
                };
            }
        };
        r.afterFrame = [&](shadow::EngineHost& h, std::size_t f) {
            if (!why.empty()) return;
            if (f == at && (h.mode() != shadow::EngineMode::Cpp || h.engineGeneration() == generation)) why = "no failover at the panic";
            if (f < ref.size() && shadow::pulseDigest(h.engine()) != ref[f]) why = "frame " + std::to_string(f + 1) + " differs from the C++ engine alone";
        };
        const HostRun b = runHost(s, r);
        const double hi = epochNowMs() + 1.0;
        if (why.empty() && !b.status.failedOver) why = "the status does not say the C++ engine took over";
        if (why.empty() && a.finalDump != b.finalDump) why = "the final state differs from the C++ engine alone";
        if (why.empty() && engineFiles(c.dir, lo, hi) != engineFiles(r.dir, lo, hi)) why = "the files differ from the C++ engine alone's";
        // Without a standby: a fresh C++ engine takes over and keeps running.
        HostSetup n = r;
        n.companion = false;
        n.dir = g_work / "host" / "failover-fresh";
        n.afterFrame = [&](shadow::EngineHost& h, std::size_t f) {
            if (why.empty() && f == at && h.mode() != shadow::EngineMode::Cpp) why = "no failover without a standby";
            if (why.empty() && f > at && h.engine().lastTick() != s.frames[f].tick) why = "the new C++ engine does not run";
        };
        const HostRun d = runHost(s, n);
        if (why.empty() && !d.status.failedOver) why = "no failover status without a standby";
        if (!why.empty()) {
            std::printf("failover %s (panic at frame %zu): %s\n", s.name.c_str(), at + 1, why.c_str());
            ++failed;
        }
        ++tested;
        ++fresh;
    }
    std::printf("failover: %d sessions, a Rust panic at a different frame in each: the standby took over in the same frame and every "
                "later frame, the final state and the files equal the C++ engine alone's; without a standby a new C++ engine took over "
                "(%d): %s\n",
                tested, fresh, failed ? "FAILED" : "ok");
    return failed ? 1 : 0;
}

// ── Faults the host must see in Rust mode (P5_PLAN.md V6) ────────────────────────────────────

int runHostSensitivity(const std::string& tracePath) {
    Session base;
    if (!tracePath.empty()) {
        TraceHeader th;
        std::string error;
        if (!readTrace(tracePath, th, base.frames, error)) { std::printf("cannot read %s\n", tracePath.c_str()); return 2; }
    } else {
        for (const auto& sc : vigil::test::scenarioCorpus()) if (sc.name == "duels") base.frames = sc.frames;
    }
    base.name = "host-sensitivity";
    if (base.frames.size() < 10) return 2;
    const std::size_t at = base.frames.size() / 3;
    int missed = 0;
    struct Case {
        const char* name;
        // what is injected before frame `at` (and maybe after)
        std::function<void(shadow::EngineHost&, std::size_t, int&)> inject;
        // expectation on the end status: 0 repaired, 1 failover, 2 standby difference
        int expect;
    };
    const std::vector<Case> cases = {
        {"one view update corrupted (one byte)", [](shadow::EngineHost& h, std::size_t, int& state) {
             h.tamperView = [&state](std::string& u) { if (state == 1 && u.size() > 200) { u[u.size() / 2] ^= 0x5A; state = 2; } };
         }, 0},
        // Byte 30 lies in the alert sequence: the update still parses, only the digests can tell.
        {"one value corrupted (only a digest can tell)", [](shadow::EngineHost& h, std::size_t, int& state) {
             h.tamperView = [&state](std::string& u) { if (state == 1 && u.size() > 40) { u[30] ^= 0x01; state = 2; } };
         }, 0},
        {"one view update truncated", [](shadow::EngineHost& h, std::size_t, int& state) {
             h.tamperView = [&state](std::string& u) { if (state == 1) { u.resize(u.size() / 2); state = 2; } };
         }, 0},
        {"every view update corrupted from then on", [](shadow::EngineHost& h, std::size_t, int& state) {
             h.tamperView = [&state](std::string& u) { if (state >= 1 && u.size() > 40) u[30] ^= 0x01; };
         }, 1},
        {"world change (Rust only)", [](shadow::EngineHost& h, std::size_t, int& state) {
             h.afterRustCall = [&state](shadow::RustEngine& r) { if (state == 1) { state = 2; r.worldChanged(); } };
         }, 2},
        {"session reset (Rust only)", [](shadow::EngineHost& h, std::size_t, int& state) {
             h.afterRustCall = [&state](shadow::RustEngine& r) { if (state == 1) { state = 2; r.resetSession(1.0); } };
         }, 2},
        // A Rust engine running another configuration than the UI's cannot be shown: the view (whose
        // configuration is the registry's) never equals it, even after a full update, so the C++
        // engine takes over — as for any Rust engine the host cannot trust.
        {"monitoring off (Rust configuration only)", [](shadow::EngineHost& h, std::size_t, int& state) {
             EngineConfig c = h.engine().config();
             c.set(h.engine().schema().find("general.monitoring"), 0.0);
             h.afterRustCall = [&state, c](shadow::RustEngine& r) { if (state == 1) { state = 2; r.setConfig(c); } };
         }, 1},
        {"a player exempted (Rust marks only)", [](shadow::EngineHost& h, std::size_t, int& state) {
             Marks m = h.engine().marks();
             for (const auto& r : h.engine().session().players()) { m.setExempt(r.key, r.name, true); break; }
             h.afterRustCall = [&state, m](shadow::RustEngine& r) { if (state == 1) { state = 2; r.setUserMarks(m); } };
         }, 2},
    };
    for (const Case& c : cases) {
        int state = 0;
        HostSetup h;
        h.strict = true;   // every slot after every call: a corrupted byte anywhere is found at once
        h.dir = g_work / "host" / "sensitivity";
        h.beforeFrame = [&](shadow::EngineHost& host, std::size_t f) {
            if (f == at) {
                c.inject(host, f, state);
                state = 1;
            }
        };
        const HostRun r = runHost(base, h);
        const shadow::HostStatus& st = r.status;
        bool ok = false;
        std::string seen;
        if (c.expect == 0) {
            ok = st.viewRepairs == 1 && st.mode == shadow::EngineMode::Rust && !st.failedOver &&
                 st.parity.state == ShadowState::Stopped && st.parity.reason == "the game is closing";
            seen = "repaired " + std::to_string(st.viewRepairs) + "x (" + st.lastRepair + ")";
        } else if (c.expect == 1) {
            ok = st.failedOver && st.reason.find("view") != std::string::npos;
            seen = st.failedOver ? "C++ " + st.reason : "no failover";
        } else {
            bool report = false;
            if (!st.parity.reportPath.empty()) {
                std::string t;
                report = readText(st.parity.reportPath, t) && t.find("driving engine: Rust") != std::string::npos &&
                         t.find("== C++ full state") != std::string::npos && t.find("== Rust full state") != std::string::npos;
            }
            ok = st.parity.state == ShadowState::Different && report && st.viewRepairs == 0 && !st.failedOver;
            seen = st.parity.state == ShadowState::Different
                       ? "standby difference at frame " + std::to_string(st.parity.differenceFrame) + " in the " + st.parity.differenceKind +
                             (report ? "; report complete" : "; REPORT MISSING") + (st.viewRepairs ? "; VIEW REPAIRED" : "; view exact")
                       : "NOT SEEN (" + describe(st.parity) + ")";
        }
        std::printf("  %-46s %s%s\n", c.name, seen.c_str(), ok ? "" : "  <-- unexpected");
        if (!ok) ++missed;
    }
    std::printf("host sensitivity (Rust drives): %s\n", missed ? "FAILED" : "every injected fault handled as specified");
    return missed ? 1 : 0;
}

// ── Cost (P5_PLAN.md V10) ────────────────────────────────────────────────────────────────────

int runHostBench(int count, std::uint64_t seed) {
    Engine probe;
    probe.initialize();
    std::vector<Session> sessions;
    for (int i = 0; i < count; ++i) sessions.push_back(generatedSession(seed, i, probe.schemaPtr()));
    struct Config {
        const char* name;
        bool rust, companion;
        double best = 1e300;
        std::vector<double> bestSamples;
    };
    bool within = true;
    // Twice: the engines' compute alone (no data folder: the budget applies here), then the product
    // as it runs, with the journal, history, marks and log files (reported; disk-bound and noisy).
    for (const bool files : {false, true}) {
        Config configs[] = {{"C++ alone (fallback, shadow off)", false, false},
                            {"C++ + Rust shadow (P4 / fallback)", false, true},
                            {"Rust alone (standby off)", true, false},
                            {"Rust + C++ standby (default)", true, true}};
        for (int round = 0; round < 3; ++round) {
            for (Config& c : configs) {
                std::vector<double> all;
                for (const Session& s : sessions) {
                    HostSetup h;
                    h.rust = c.rust;
                    h.companion = c.companion;
                    h.strict = false;
                    h.timing = true;
                    h.files = files;
                    h.dir = g_work / "host" / "bench";
                    const HostRun r = runHost(s, h);
                    all.insert(all.end(), r.frameMicros.begin(), r.frameMicros.end());
                }
                double sum = 0.0;
                for (double v : all) sum += v;
                const double avg = all.empty() ? 0.0 : sum / static_cast<double>(all.size());
                if (avg < c.best) { c.best = avg; c.bestSamples = all; }
            }
        }
        std::printf("bench (%s): %d generated sessions, best of 3 alternating rounds, per frame (host.frame: all the engine work of a pump)\n",
                    files ? "with the data folder: journal, history, marks, log" : "compute only, no data folder", count);
        for (const Config& c : configs) {
            std::printf("  %-36s avg %8.2f us  p50 %8.2f  p99 %8.2f  max %9.2f\n", c.name, c.best, percentile(c.bestSamples, 0.5),
                        percentile(c.bestSamples, 0.99), percentile(c.bestSamples, 1.0));
        }
        if (files) continue;
        const double cppAlone = configs[0].best, p4 = configs[1].best, rustAlone = configs[2].best, rustStandby = configs[3].best;
        within = rustAlone <= cppAlone + 250.0 && rustStandby <= p4 + 250.0 &&
                 percentile(configs[3].bestSamples, 0.99) <= percentile(configs[1].bestSamples, 0.99) + 1000.0;
        std::printf("  budget (P5_PLAN V10, compute: Rust alone <= C++ alone + 250 us; Rust + standby <= P4 + 250 us; p99 overhead <= 1 ms): %s\n",
                    within ? "within" : "EXCEEDED");
    }
    return within ? 0 : 1;
}

int usage() {
    std::printf("usage: VigilShadow (--trace <f> | --corpus | --generated | --sensitivity | --bench | --primary | --sinks | --failover |\n"
                "                    --host-sensitivity | --host-bench | --all) [--count N] [--seed S] [--strict-count N] [--work <dir>]\n");
    return 2;
}

}  // namespace

int main(int argc, char** argv) {
    std::string mode, trace;
    int count = 1000;
    std::uint64_t seed = 20261127;
    for (int i = 1; i < argc; ++i) {
        const std::string a = argv[i];
        if (a == "--trace" && i + 1 < argc) { trace = argv[++i]; if (mode.empty()) mode = "trace"; }
        else if (a == "--corpus" || a == "--generated" || a == "--sensitivity" || a == "--bench" || a == "--all" || a == "--primary" ||
                 a == "--sinks" || a == "--failover" || a == "--host-sensitivity" || a == "--host-bench") mode = a.substr(2);
        else if (a == "--count" && i + 1 < argc) count = std::atoi(argv[++i]);
        else if (a == "--strict-count" && i + 1 < argc) g_strictCount = std::atoi(argv[++i]);
        else if (a == "--seed" && i + 1 < argc) seed = std::strtoull(argv[++i], nullptr, 10);
        else if (a == "--work" && i + 1 < argc) g_work = argv[++i];
        else if (a == "--marks" && i + 1 < argc) g_marksFile = argv[++i];
        else if (a == "--config" && i + 1 < argc) g_configFile = argv[++i];
        else if (a == "--history" && i + 1 < argc) g_historyFile = argv[++i];
        else return usage();
    }
    if (mode.empty()) return usage();
    if (!Shadow::built()) { std::printf("this VigilShadow was built without the Rust engine (VIGIL_RUST_ENGINE=OFF)\n"); return 2; }
    std::error_code ec;
    fs::remove_all(g_work / "reports", ec);
    if (mode == "trace") return runTrace(trace);
    if (mode == "corpus") return runCorpus();
    if (mode == "generated") return runGenerated(count, seed);
    if (mode == "sensitivity") return runSensitivity(trace);
    if (mode == "bench") return runBench(count, seed);
    if (mode == "primary") return runPrimary(count, seed, trace);
    if (mode == "sinks") return runSinks(count, seed, trace);
    if (mode == "failover") return runFailover(count, seed);
    if (mode == "host-sensitivity") return runHostSensitivity(trace);
    if (mode == "host-bench") return runHostBench(count, seed);
    int rc = 0;
    // The C++ fallback mode: P4's shadow, unchanged.
    if (!trace.empty()) rc |= runTrace(trace);
    rc |= runCorpus();
    rc |= runGenerated(count, seed);
    rc |= runSensitivity(trace);
    // The Rust engine driving (P5).
    rc |= runPrimary(count, seed, trace);
    rc |= runSinks(std::min(count, 200), seed, trace);
    rc |= runFailover(std::min(count, 100), seed);
    rc |= runHostSensitivity(trace);
    fs::remove_all(g_work / "sessions", ec);
    fs::remove_all(g_work / "host", ec);
    return rc ? 1 : 0;
}
