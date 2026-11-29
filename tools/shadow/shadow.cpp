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
#include "../../src/detection/trace.h"
#include "../../src/shadow/shadow.h"
#include "../../tests/corpus.h"
#include "../../tests/generator.h"

#include <algorithm>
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

int usage() {
    std::printf("usage: VigilShadow (--trace <f> | --corpus | --generated | --sensitivity | --bench | --all) [--count N] [--seed S] "
                "[--work <dir>] [--trace <f>]\n");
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
        else if (a == "--corpus" || a == "--generated" || a == "--sensitivity" || a == "--bench" || a == "--all") mode = a.substr(2);
        else if (a == "--count" && i + 1 < argc) count = std::atoi(argv[++i]);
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
    int rc = 0;
    if (!trace.empty()) rc |= runTrace(trace);
    rc |= runCorpus();
    rc |= runGenerated(count, seed);
    rc |= runSensitivity(trace);
    fs::remove_all(g_work / "sessions", ec);
    return rc ? 1 : 0;
}
