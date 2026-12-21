// VigilShadow — the engine host, offline (RUST_PLAN.md P4, P5; P5_PLAN.md V4–V10,
// P5_COMPLETION_PLAN.md V3, V5–V7).
//
// Runs the engine host exactly as Vigil.dll builds it (src/shadow/host.cpp + vigil_runtime.lib through
// the C ABI), with the host calls game/runtime.cpp makes, over recorded and generated sessions:
//
//   VigilShadow --trace <file.vtrace> [--marks <marks.json>] [--config <engine-config.json>]
//               [--history <players.json>] [--expect <host-sessions.txt>]
//         a recorded trace (a live session's start state may be given: mid-session changes of
//         settings or marks are not in a trace)
//   VigilShadow --primary [--count N] [--seed S] [--trace <golden>] [--expect <file>]
//         the golden trace, the corpus and N generated sessions with live-like host events — the
//         user's marks edits between frames (through the C ABI, the interface's own edits: ABI 8),
//         world changes reported directly and in the next frame, session resets, a history file:
//         every session's line — folded from the Rust engine's digests, what the engine concluded
//         after every frame, at the end (its full state, every sweep slot) and the files it wrote —
//         equals the C++ engine's frozen reference (tests/fixtures/engine-reference/host-sessions.txt)
//   VigilShadow --reference <out> [--count N] [--seed S] [--trace <golden>]
//         writes those lines (an intended behavior change: tests/fixtures/engine-reference/README.md)
//   VigilShadow --restart [--count N]        a Rust panic at a different frame of each session: a
//         fresh Rust engine takes over in the same frame and runs every later one; a second panic
//         stops it, and the user's marks edits are still saved (by the interface's standby store:
//         a Rust marks store on the user's file, as vigil-app App::standby keeps it)
//   VigilShadow --host-sensitivity [--trace <f>] [--expect <file>]   faults the host restarts or
//         stops on, and faults only the reference can see
//   VigilShadow --runtime [--count N] [--trace <golden>] [--runtime-expect <runtime-outputs.txt>]
//         the runtime's data path (RUST_PLAN P7D): its real decision code on the Rust engine's queries
//         after every frame — chat alerts, the briefing, highlight styles and trigger, /vigil lookups —
//         equals the frozen outputs (tests/fixtures/engine-reference/runtime-outputs.txt, which the
//         pre-switch code on the C++ view also produced until the P7D completion removed it);
//         --runtime-reference <out> writes them
//   VigilShadow --host-bench [--count N]     the cost per frame
//   VigilShadow --plans [--count N] [--seed S] [--trace <golden>]   every session --primary and --runtime
//         run (the trace, the corpus, the generated sessions with their host events, marks, history and
//         settings), as text on standard output, for the Rust runtime's harness (P9_PLAN.md §4.5:
//         vigil-runtime-harness host|runtime -): per session "session <name>", "marks <hex|->",   (hex "=": empty)
//         "history <hex|->", "config <frame> <hex json>"..., "event <frame> <kind> <action> <hex key>
//         <hex name>"..., "frames <n>" and n trace frame lines; "end" after the last session
//   VigilShadow --all [--count N] [--trace <file>] [--expect <file>]   trace, primary, restart,
//         host sensitivity
//   common: --work <dir> (data folders; default ./shadow-work)
//
// Exit 0: everything as specified · 1 otherwise · 2 usage.

#include "../../src/core/clock.h"
#include "../../src/core/json.h"
#include "../../src/core/log.h"
#include "../../src/detection/trace.h"
#include "../../src/game/alerts.h"
#include "../../src/game/chat_language.h"
#include "../../src/shadow/host.h"
#include "../../src/shadow/vigil_rs.h"
#include "../../tests/corpus.h"
#include "../../tests/generator.h"

#include <fcntl.h>
#include <io.h>

#include <algorithm>
#include <cctype>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <functional>
#include <map>
#include <random>
#include <string>
#include <vector>

using namespace vigil;
using namespace vigil::detection;

namespace fs = std::filesystem;

namespace {

fs::path g_work = "shadow-work";

bool writeText(const fs::path& p, const std::string& text) {
    std::error_code ec;
    fs::create_directories(p.parent_path(), ec);
    std::ofstream out(p, std::ios::binary | std::ios::trunc);
    return static_cast<bool>(out << text);
}

bool readText(const fs::path& p, std::string& out) {
    std::ifstream in(p, std::ios::binary);
    if (!in) return false;
    out.assign(std::istreambuf_iterator<char>(in), std::istreambuf_iterator<char>());
    return true;
}

// ── Host events (what the DLL's runtime does between frames) ────────────────────────────────

enum class EventKind { WorldChange, Reset, Marks };

struct Event {
    std::size_t frame = 0;
    EventKind kind = EventKind::Marks;
    int action = 0;          // marks: which operation
    std::string key, name;   // marks: whom
};

struct Session {
    std::string name;
    std::vector<WorldFrame> frames;
    std::vector<std::pair<long long, EngineConfig>> configs;
    std::string marks;                 // marks file ("" = none)
    bool hasHistory = false;
    std::string history;               // history file bytes
    std::vector<Event> events;
};

// The user's marks action as the interface makes it: one edit (vigil-app state::MarkEdit, ABI 8).
shadow::RustEngine::MarkEdit editOf(const Event& ev) {
    shadow::RustEngine::MarkEdit e;
    e.key = ev.key;
    e.name = ev.name;
    switch (ev.action % 9) {
        case 0: e.op = VIGIL_RS_EDIT_WATCH; e.on = true; break;
        case 1: e.op = VIGIL_RS_EDIT_WATCH; e.on = false; break;
        case 2: e.op = VIGIL_RS_EDIT_CONFIRM; e.reasons = {"Reach", "KillAura"}; e.confidence = 55.5f; break;
        case 3: e.op = VIGIL_RS_EDIT_UNCONFIRM; break;
        case 4: e.op = VIGIL_RS_EDIT_EXEMPT; e.on = true; break;
        case 5: e.op = VIGIL_RS_EDIT_EXEMPT; e.on = false; break;
        case 6: e.op = VIGIL_RS_EDIT_NOTE; e.note = "seen in " + ev.name + "'s party"; break;
        case 7: e.op = VIGIL_RS_EDIT_REMOVE; break;
        default:
            e.op = VIGIL_RS_EDIT_ADD_BY_NAME;
            e.kind = ev.action % 2 ? VIGIL_RS_MARK_WATCH : VIGIL_RS_MARK_EXEMPT;
            e.key.clear();
            break;
    }
    return e;
}

// A fresh Rust marks store on the file at `path` (what the interface's standby store is when no engine
// runs: the engine's marks, with the user's file); false when it cannot be made.
bool marksStoreAt(const fs::path& path, shadow::RustEngine& store) {
    return store.create() && store.setPaths(std::string(), path.string(), std::string());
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

// The fixed sessions: the trace (when given) and the corpus.
bool fixedSessions(const std::string& tracePath, std::vector<Session>& out) {
    if (!tracePath.empty()) {
        TraceHeader th;
        Session s;
        std::string error;
        if (!readTrace(tracePath, th, s.frames, error)) { std::printf("cannot read %s: %s\n", tracePath.c_str(), error.c_str()); return false; }
        s.name = "trace-" + fs::path(tracePath).stem().string();
        out.push_back(std::move(s));
    }
    for (const auto& sc : vigil::test::scenarioCorpus()) {
        Session s;
        s.name = "corpus-" + sc.name;
        s.frames = sc.frames;
        out.push_back(std::move(s));
    }
    return true;
}

// ── The files the engine wrote ───────────────────────────────────────────────────────────────

// Numbers inside the run's wall-clock window become NOW (VALIDATION.md §9: the same rule as the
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

// ── The per-session reference line (P5 completion: tests/fixtures/engine-reference) ─────────

struct Fold {
    std::uint64_t h = 1469598103934665603ull;
    void add(std::uint64_t v) {
        h = (h ^ v) * 1099511628211ull;
        h ^= h >> 32;
    }
};

std::uint64_t fnvOf(const std::string& s) {
    std::uint64_t h = 1469598103934665603ull;
    for (unsigned char c : s) { h ^= c; h *= 1099511628211ull; }
    return h;
}

// What the engine concluded after every frame (the pulse, the extras the pulse does not cover, the
// marks) and at the end (every sweep slot), folded: read from the Rust engine (vigil_rs_engine_digest).
// Since the P7D completion no C++ copy of its state exists to read once no engine runs: a frame after a
// stop folds nothing (`unread`; such runs are never compared with the reference).
struct SessionTrace {
    Fold pulse, extras, marks, sweep;
    std::size_t frames = 0;
    std::uint64_t slots = 0;
    std::size_t fromRust = 0;   // digests read from the Rust engine
    std::size_t unread = 0;     // frames after which no engine ran
    std::string problem;        // the first digest that could not be read from a running engine

    std::uint64_t read(shadow::EngineHost& host, std::uint32_t kind, std::uint64_t slot, const char* what) {
        std::uint64_t rust = 0;
        if (!host.rust().digest(kind, slot, rust)) {
            if (problem.empty()) problem = std::string("the Rust engine's ") + what + " digest could not be read: " + host.rust().failure();
            return 0;
        }
        ++fromRust;
        return rust;
    }
    void afterFrame(shadow::EngineHost& host) {
        ++frames;
        if (!host.running() || !host.rust().exists()) { ++unread; return; }
        pulse.add(read(host, VIGIL_RS_DIGEST_PULSE, 0, "pulse"));
        extras.add(read(host, VIGIL_RS_DIGEST_EXTRAS, 0, "extras"));
        marks.add(read(host, VIGIL_RS_DIGEST_MARKS, 0, "marks"));
    }
    void atEnd(shadow::EngineHost& host) {
        if (!host.running() || !host.rust().exists()) return;
        slots = read(host, VIGIL_RS_DIGEST_SWEEP_SLOTS, 0, "sweep slot count");
        for (std::uint64_t s = 0; s < slots; ++s) sweep.add(read(host, VIGIL_RS_DIGEST_SWEEP, s, "sweep"));
    }
};

std::string sessionLine(const std::string& name, const SessionTrace& t, const std::string& dump, const std::string& files) {
    char buf[512];
    std::snprintf(buf, sizeof buf, "host %s frames=%zu pulse=%016llx extras=%016llx marks=%016llx sweep=%016llx:%llu dump=%016llx files=%016llx:%zu",
                  name.c_str(), t.frames, static_cast<unsigned long long>(t.pulse.h), static_cast<unsigned long long>(t.extras.h),
                  static_cast<unsigned long long>(t.marks.h), static_cast<unsigned long long>(t.sweep.h),
                  static_cast<unsigned long long>(t.slots), static_cast<unsigned long long>(fnvOf(dump)),
                  static_cast<unsigned long long>(fnvOf(files)), files.size());
    return buf;
}

// The reference (--expect): session name -> line.
std::map<std::string, std::string> g_reference;
std::string g_referencePath;

bool loadReference(const std::string& path) {
    std::string text;
    if (!readText(path, text)) { std::printf("cannot read the reference %s\n", path.c_str()); return false; }
    std::size_t pos = 0;
    while (pos < text.size()) {
        std::size_t nl = text.find('\n', pos);
        if (nl == std::string::npos) nl = text.size();
        std::string line = text.substr(pos, nl - pos);
        pos = nl + 1;
        if (!line.empty() && line.back() == '\r') line.pop_back();
        if (line.rfind("host ", 0) != 0) continue;
        const std::size_t sp = line.find(' ', 5);
        g_reference[line.substr(5, sp - 5)] = line;
    }
    g_referencePath = path;
    std::printf("reference: %zu sessions (%s)\n", g_reference.size(), path.c_str());
    return true;
}

// "" when `line` is the reference's line of its session (or no reference was given); else why not.
// `missing` counts sessions the reference has no line for.
std::string againstReference(const std::string& name, const std::string& line, std::size_t* missing) {
    if (g_referencePath.empty()) return {};
    auto it = g_reference.find(name);
    if (it == g_reference.end()) {
        if (missing) ++*missing;
        return {};
    }
    if (it->second == line) return {};
    return "differs from the C++ engine's reference\n     reference: " + it->second + "\n     now:       " + line;
}

// ── One session through the engine host, as Runtime::initialize / pump do it ─────────────────

struct HostSetup {
    fs::path dir;                  // the session's data folder (files, logs)
    bool timing = false;
    bool files = true;             // false: no data folder (the engine's compute alone, --host-bench)
    int restarts = 0;              // fresh engines the host may start after a failure
    // Fault injection: before frame f (host events already applied).
    std::function<void(shadow::EngineHost&, std::size_t)> beforeFrame;
    // Per-frame observation after the frame.
    std::function<void(shadow::EngineHost&, std::size_t)> afterFrame;
};

struct HostRun {
    shadow::HostStatus status;
    std::size_t frames = 0, marksActions = 0, worldChanges = 0, resets = 0;
    std::size_t standbyEdits = 0;        // marks edits made while no engine ran (the standby store's)
    std::string problem;                 // the first disagreement this harness found itself
    std::vector<double> frameMicros;     // host.frame per frame (timing)
    std::string finalDump;               // the Rust engine's full state at the end (parity format)
    std::uint64_t userMarks = 0;         // the marks the user last saw (the engine's, or the standby store's), digest
    bool marksReadOnly = false;          // the marks file opened read-only (a newer format: never written)
    SessionTrace trace;
    std::string files;                   // engineFiles() after the run
    std::uint64_t generation = 0;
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
    const double lo = clock::epochNowMs() - 1.0;

    shadow::EngineHost host;
    host.initialize();
    std::size_t next = 0;
    std::vector<const EngineConfig*> initial;
    while (next < s.configs.size() && s.configs[next].first < 0) initial.push_back(&s.configs[next++].second);
    shadow::HostOptions o;
    o.restarts = h.restarts;
    if (s.frames.empty()) return res;
    for (const EngineConfig* c : initial) host.setConfig(*c);   // the loaded settings, before the start
    host.start(h.files ? filesIn(h.dir) : shadow::HostFiles{}, o, s.frames.front().timeMs);

    // The marks the user sees: the engine's while one runs; once none does, the interface's standby store
    // (a Rust marks store on the user's file, made when first needed: vigil-app App::standby).
    shadow::RustEngine standby;
    auto noteMarks = [&] {
        if (!host.running()) return;
        host.rust().digest(VIGIL_RS_DIGEST_MARKS, 0, res.userMarks);
        res.marksReadOnly = host.queryState().marksReadOnly;
    };
    noteMarks();
    std::size_t ev = 0;
    for (std::size_t f = 0; f < s.frames.size(); ++f) {
        WorldFrame frame = s.frames[f];
        // Top of the pump: settings -> the host (what Runtime::syncSettings does).
        while (next < s.configs.size() && s.configs[next].first == static_cast<long long>(f)) host.setConfig(s.configs[next++].second);
        for (; ev < s.events.size() && s.events[ev].frame == f; ++ev) {
            const Event& x = s.events[ev];
            if (x.kind == EventKind::WorldChange) {
                host.worldChanged();
                frame.worldChanged = true;   // the runtime also carries it on the next frame
                ++res.worldChanges;
            } else if (x.kind == EventKind::Reset) {
                host.resetSession(frame.timeMs);
                ++res.resets;
            } else {
                // The interface, between pumps: the user's edit, on the engine itself (ABI 8).
                const shadow::RustEngine::MarkEdit edit = editOf(x);
                if (host.running()) {
                    if (!host.rust().editMarks(edit) && res.problem.empty()) res.problem = "a marks edit was refused: " + host.rust().failure();
                    host.noteExternalChange();
                    noteMarks();
                } else if (h.files) {
                    if (!standby.exists() && !marksStoreAt(h.dir / "history" / "marks.json", standby) && res.problem.empty()) {
                        res.problem = "the standby marks store could not be made: " + standby.failure();
                    }
                    if (standby.exists() && standby.editMarks(edit)) {
                        standby.digest(VIGIL_RS_DIGEST_MARKS, 0, res.userMarks);
                        ++res.standbyEdits;
                    }
                }
                ++res.marksActions;
            }
        }
        if (h.beforeFrame) h.beforeFrame(host, f);
        const auto t0 = std::chrono::steady_clock::now();
        host.frame(frame);
        if (h.timing) res.frameMicros.push_back(std::chrono::duration<double, std::micro>(std::chrono::steady_clock::now() - t0).count());
        ++res.frames;
        res.trace.afterFrame(host);
        noteMarks();
        if (h.afterFrame) h.afterFrame(host, f);
    }
    // The full state in the parity format: the Rust engine's own dump (none once no engine runs).
    if (host.running() && host.rust().exists()) {
        res.finalDump = host.rust().dump();
        if (res.finalDump.empty() && res.problem.empty()) res.problem = "the Rust engine's full state could not be read at the end";
    }
    res.trace.atEnd(host);
    if (res.problem.empty() && !res.trace.problem.empty()) res.problem = res.trace.problem;
    res.generation = host.engineGeneration();
    host.shutdown();
    standby.destroy();
    res.status = host.status();
    if (h.files) res.files = engineFiles(h.dir, lo, clock::epochNowMs() + 1.0);
    return res;
}

// A run is clean when the Rust engine ran throughout and the harness found nothing either.
std::string hostVerdict(const HostRun& r) {
    const shadow::HostStatus& st = r.status;
    if (!r.problem.empty()) return "PROBLEM: " + r.problem;
    if (st.state != shadow::EngineState::Running) return "ENGINE NOT RUNNING: " + st.reason;
    if (r.files.find("MALFORMED") != std::string::npos) return "a malformed log line";
    return {};
}

// Optional start state for --trace (a live session's).
std::string g_marksFile, g_configFile, g_historyFile;

int runTrace(const std::string& path) {
    TraceHeader h;
    Session s;
    std::string error;
    if (!readTrace(path, h, s.frames, error)) { std::printf("cannot read %s: %s\n", path.c_str(), error.c_str()); return 2; }
    s.name = "trace-" + fs::path(path).stem().string();
    if (!g_marksFile.empty() && !readText(g_marksFile, s.marks)) { std::printf("cannot read %s\n", g_marksFile.c_str()); return 2; }
    if (!g_historyFile.empty()) {
        if (!readText(g_historyFile, s.history)) { std::printf("cannot read %s\n", g_historyFile.c_str()); return 2; }
        s.hasHistory = true;
    }
    if (!g_configFile.empty()) {
        shadow::EngineHost probe;
        probe.initialize();
        std::string doc;
        EngineConfig c(probe.schemaPtr());
        if (!readText(g_configFile, doc) || !configFromJson(doc, probe.schemaPtr(), c, error)) {
            std::printf("cannot use %s as an engine configuration: %s\n", g_configFile.c_str(), error.c_str());
            return 2;
        }
        s.configs.push_back({-1, c});
    }
    HostSetup hs;
    hs.dir = g_work / "host" / "trace";
    const HostRun r = runHost(s, hs);
    std::string why = hostVerdict(r);
    // A trace with a start state of its own is not the reference's session.
    if (why.empty() && g_marksFile.empty() && g_historyFile.empty() && g_configFile.empty()) {
        why = againstReference(s.name, sessionLine(s.name, r.trace, r.finalDump, r.files), nullptr);
    }
    std::printf("trace %s: %zu frames, %zu Rust digests, %llu runtime queries: %s\n", s.name.c_str(), r.frames, r.trace.fromRust,
                static_cast<unsigned long long>(r.status.queries),
                why.empty() ? (g_referencePath.empty() ? "the Rust engine ran every frame" : "= the C++ engine's reference") : why.c_str());
    return why.empty() && r.frames == s.frames.size() ? 0 : 1;
}

int runPrimary(int count, std::uint64_t seed, const std::string& tracePath) {
    std::vector<Session> sessions;
    if (!fixedSessions(tracePath, sessions)) return 2;
    shadow::EngineHost probe;
    probe.initialize();
    const std::size_t fixed = sessions.size();
    int failed = 0;
    std::size_t frames = 0, marks = 0, worlds = 0, resets = 0, matched = 0, missing = 0;
    std::uint64_t rustDigests = 0, slots = 0, queries = 0;
    for (std::size_t i = 0; i < fixed + static_cast<std::size_t>(count); ++i) {
        const Session s = i < fixed ? sessions[i] : generatedSession(seed, static_cast<int>(i - fixed), probe.schemaPtr());
        HostSetup h;
        h.dir = g_work / "host" / "primary";
        const HostRun r = runHost(s, h);
        rustDigests += r.trace.fromRust;
        slots += r.trace.slots;
        queries += r.status.queries;
        frames += r.frames;
        marks += r.marksActions;
        worlds += r.worldChanges;
        resets += r.resets;
        std::string v = hostVerdict(r);
        if (v.empty()) {
            const std::size_t before = missing;
            v = againstReference(s.name, sessionLine(s.name, r.trace, r.finalDump, r.files), &missing);
            if (v.empty() && missing == before && !g_referencePath.empty()) ++matched;
        }
        if (!v.empty()) {
            std::printf("primary %s: %s\n", s.name.c_str(), v.c_str());
            if (++failed >= 5) break;
        }
        if (i >= fixed && (i - fixed + 1) % 250 == 0) std::printf("  %zu/%d generated sessions\n", i - fixed + 1, count);
    }
    std::printf("primary: %zu fixed + %d generated sessions (seed %llu), %zu frames; host events: %zu marks edits (through the C ABI), "
                "%zu world changes, %zu resets; session lines folded from %llu Rust digests (%llu sweep slots at the ends), %llu runtime "
                "queries: %s\n",
                fixed, count, static_cast<unsigned long long>(seed), frames, marks, worlds, resets, static_cast<unsigned long long>(rustDigests),
                static_cast<unsigned long long>(slots), static_cast<unsigned long long>(queries),
                failed ? "PROBLEMS" : "the Rust engine ran every frame of every session");
    if (!g_referencePath.empty()) {
        std::printf("primary against the C++ engine's reference: %zu sessions identical (state after every frame, at the end, files)%s\n",
                    matched, missing ? (", " + std::to_string(missing) + " not in the reference").c_str() : "");
    }
    return failed ? 1 : 0;
}

int runReference(int count, std::uint64_t seed, const std::string& tracePath, const std::string& out) {
    std::vector<Session> sessions;
    if (!fixedSessions(tracePath, sessions)) return 2;
    shadow::EngineHost probe;
    probe.initialize();
    std::string text = "# VigilShadow host sessions, format 1: the Rust engine driving the engine host alone (seed " + std::to_string(seed) + ")\n";
    int failed = 0;
    const std::size_t fixed = sessions.size();
    for (std::size_t i = 0; i < fixed + static_cast<std::size_t>(count); ++i) {
        const Session s = i < fixed ? sessions[i] : generatedSession(seed, static_cast<int>(i - fixed), probe.schemaPtr());
        HostSetup h;
        h.dir = g_work / "host" / "reference";
        const HostRun r = runHost(s, h);
        const std::string why = hostVerdict(r);
        if (!why.empty()) {
            std::printf("reference %s: %s\n", s.name.c_str(), why.c_str());
            ++failed;
        }
        text += sessionLine(s.name, r.trace, r.finalDump, r.files) + "\n";
        if (i >= fixed && (i - fixed + 1) % 250 == 0) std::printf("  %zu/%d generated sessions\n", i - fixed + 1, count);
    }
    if (!writeText(out, text)) { std::printf("cannot write %s\n", out.c_str()); return 1; }
    std::printf("reference: %zu sessions -> %s\n", fixed + static_cast<std::size_t>(count), out.c_str());
    return failed ? 1 : 0;
}

// ── Restart (P5_COMPLETION_PLAN.md V5) ───────────────────────────────────────────────────────

// The marks file the run left, as a fresh Rust marks store reads it (the next game start's engine, or the
// interface's standby store), against the marks the user last saw.
std::string marksFileAgrees(const fs::path& dir, const HostRun& r) {
    if (r.marksReadOnly) return {};   // a newer-format file is never written
    shadow::RustEngine store;
    std::uint64_t file = 0;
    if (!marksStoreAt(dir / "history" / "marks.json", store) || !store.digest(VIGIL_RS_DIGEST_MARKS, 0, file)) {
        return "the marks file could not be read: " + store.failure();
    }
    char d[64];
    std::snprintf(d, sizeof d, "file %016llx, seen %016llx", static_cast<unsigned long long>(file), static_cast<unsigned long long>(r.userMarks));
    return file == r.userMarks ? std::string() : "the marks file lost what the user sees (" + std::string(d) + ")";
}

int runRestart(int count, std::uint64_t seed) {
    shadow::EngineHost probe;
    probe.initialize();
    int failed = 0, tested = 0, standbyEdits = 0;
    std::uint64_t queries = 0;
    for (int i = 0; i < count && failed < 5; ++i) {
        Session s = generatedSession(seed, i, probe.schemaPtr());
        if (s.frames.size() < 40) continue;
        const std::size_t at = 10 + (static_cast<std::size_t>(i) * 7919u) % (s.frames.size() - 20);
        // One panic: a fresh Rust engine takes over in the same frame and runs every later one.
        std::string why;
        int armed = 0;
        HostSetup h;
        h.restarts = 1;
        h.dir = g_work / "host" / "restart";
        h.beforeFrame = [&](shadow::EngineHost& host, std::size_t f) {
            if (f == at) {
                armed = 1;
                host.afterRustCall = [&armed](shadow::RustEngine& rust) {
                    if (armed > 0) { --armed; rust.selftestPanic(); }
                };
            }
        };
        h.afterFrame = [&](shadow::EngineHost& host, std::size_t f) {
            if (!why.empty() || f < at) return;
            if (host.state() != shadow::EngineState::Restarted || host.engineGeneration() != 1) why = "no restart at the panic";
            else if (host.queryState().lastTimeMs != s.frames[f].timeMs) why = "frame " + std::to_string(f + 1) + ": the fresh engine did not run it";
        };
        const HostRun a = runHost(s, h);
        if (why.empty() && a.status.restarts != 1) why = "restarts " + std::to_string(a.status.restarts);
        if (why.empty() && !a.problem.empty()) why = a.problem;
        if (why.empty()) why = marksFileAgrees(h.dir, a);
        // A second panic stops the engine; a marks edit after it is still saved.
        const std::size_t at2 = at + (s.frames.size() - at) / 2;
        Event edit{at2 + 2, EventKind::Marks, 0, "name:AfterStop", "AfterStop"};
        if (at2 + 2 < s.frames.size()) {
            s.events.push_back(edit);
            std::stable_sort(s.events.begin(), s.events.end(), [](const Event& x, const Event& y) { return x.frame < y.frame; });
        }
        HostSetup b = h;
        b.dir = g_work / "host" / "restart-stop";
        b.beforeFrame = [&](shadow::EngineHost& host, std::size_t f) {
            if (f == at || f == at2) {
                armed = 1;
                host.afterRustCall = [&armed](shadow::RustEngine& rust) {
                    if (armed > 0) { --armed; rust.selftestPanic(); }
                };
            }
        };
        b.afterFrame = [&](shadow::EngineHost& host, std::size_t f) {
            if (why.empty() && f >= at2 && host.state() != shadow::EngineState::Stopped) why = "not stopped after the second panic";
        };
        const HostRun c = runHost(s, b);
        queries += a.status.queries + c.status.queries;
        standbyEdits += static_cast<int>(c.standbyEdits);
        if (why.empty() && c.status.state != shadow::EngineState::Stopped) why = "the second failure did not stop the engine";
        if (why.empty() && !c.problem.empty()) why = c.problem;
        if (why.empty() && at2 + 2 < s.frames.size() && !c.marksReadOnly) {
            std::string file;
            readText(b.dir / "history" / "marks.json", file);
            if (file.find("\"name:AfterStop\"") == std::string::npos) why = "a marks edit after the stop was not saved";
        }
        if (why.empty()) why = marksFileAgrees(b.dir, c);
        if (!why.empty()) {
            std::printf("restart %s (panic at frame %zu): %s\n", s.name.c_str(), at + 1, why.c_str());
            ++failed;
        }
        ++tested;
    }
    std::printf("restart: %d sessions, a Rust panic at a different frame in each: a fresh Rust engine took over in the same frame and ran "
                "every later one, the marks file = what the user sees; a second panic stopped it and %d later marks edits were saved by the "
                "standby store; %llu runtime queries answered: %s\n",
                tested, standbyEdits, static_cast<unsigned long long>(queries), failed ? "FAILED" : "ok");
    return failed ? 1 : 0;
}

// ── Faults the host and the reference must see (P5_COMPLETION_PLAN.md V6) ────────────────────

int runHostSensitivity(const std::string& tracePath) {
    Session base;
    if (!tracePath.empty()) {
        TraceHeader th;
        std::string error;
        if (!readTrace(tracePath, th, base.frames, error)) { std::printf("cannot read %s\n", tracePath.c_str()); return 2; }
        base.name = "trace-" + fs::path(tracePath).stem().string();
    } else {
        for (const auto& sc : vigil::test::scenarioCorpus()) if (sc.name == "duels") base.frames = sc.frames;
        base.name = "corpus-duels";
    }
    if (base.frames.size() < 10) return 2;
    const std::size_t at = base.frames.size() / 3;
    const bool reference = g_reference.count(base.name) != 0;
    int missed = 0;
    enum Expect { Stopped, Restarted, Reference };
    struct Case {
        const char* name;
        // what is injected before frame `at` (and maybe after)
        std::function<void(shadow::EngineHost&, int&)> inject;
        Expect expect;
    };
    const std::vector<Case> cases = {
        {"none (the clean session)", [](shadow::EngineHost&, int&) {}, Reference},
        // A Rust engine running another configuration than the settings' (its digest is checked after
        // every call); the fresh engine gets the settings' configuration.
        {"monitoring off (Rust configuration only)", [](shadow::EngineHost& h, int& state) {
             EngineConfig c = h.config();
             c.set(h.schema().find("general.monitoring"), 0.0);
             h.afterRustCall = [&state, c](shadow::RustEngine& r) { if (state == 1) { state = 2; r.setConfig(c); } };
         }, Restarted},
        // A caught panic in one call; a fresh engine takes over.
        {"one panic", [](shadow::EngineHost& h, int& state) {
             h.afterRustCall = [&state](shadow::RustEngine& r) { if (state == 1) { state = 2; r.selftestPanic(); } };
         }, Restarted},
        // Every engine fails from then on: the restarted one too, and the host stops.
        {"a panic in every engine from then on", [](shadow::EngineHost& h, int& state) {
             h.afterRustCall = [&state](shadow::RustEngine& r) { if (state >= 1) r.selftestPanic(); };
         }, Stopped},
        // Engine-side faults the host cannot tell from the engine's own work: only the reference can.
        {"world change (Rust only)", [](shadow::EngineHost& h, int& state) {
             h.afterRustCall = [&state](shadow::RustEngine& r) { if (state == 1) { state = 2; r.worldChanged(); } };
         }, Reference},
        {"session reset (Rust only)", [](shadow::EngineHost& h, int& state) {
             h.afterRustCall = [&state](shadow::RustEngine& r) { if (state == 1) { state = 2; r.resetSession(1.0); } };
         }, Reference},
        {"a player exempted (inside a call)", [](shadow::EngineHost& h, int& state) {
             shadow::RustEngine::MarkEdit e;
             e.op = VIGIL_RS_EDIT_EXEMPT;
             e.on = true;
             for (const shadow::RuntimePlayer& p : h.queryPlayers()) { e.key = p.key; e.name = p.name; break; }
             h.afterRustCall = [&state, e](shadow::RustEngine& r) { if (state == 1) { state = 2; r.editMarks(e); } };
         }, Reference},
    };
    for (std::size_t k = 0; k < cases.size(); ++k) {
        const Case& c = cases[k];
        int state = 0;
        HostSetup h;
        h.restarts = 1;
        h.dir = g_work / "host" / "sensitivity";
        h.beforeFrame = [&](shadow::EngineHost& host, std::size_t f) {
            if (f == at) {
                c.inject(host, state);
                state = 1;
            }
        };
        const HostRun r = runHost(base, h);
        const shadow::HostStatus& st = r.status;
        bool ok = false;
        std::string seen;
        if (c.expect == Stopped) {
            ok = st.state == shadow::EngineState::Stopped && st.restarts == 1 && st.reason.find("panicked") != std::string::npos;
            seen = "restarted " + std::to_string(st.restarts) + "x, then " + (st.state == shadow::EngineState::Stopped ? "stopped: " + st.reason : "NOT STOPPED");
        } else if (c.expect == Restarted) {
            ok = st.state == shadow::EngineState::Restarted && st.restarts == 1;
            seen = st.state == shadow::EngineState::Restarted ? "a fresh engine took over: " + st.reason : "NOT RESTARTED (" + st.reason + ")";
        } else if (!reference) {
            ok = true;
            seen = "not checked: the reference has no line for " + base.name;
        } else {
            const std::string diff = againstReference(base.name, sessionLine(base.name, r.trace, r.finalDump, r.files), nullptr);
            const bool clean = k == 0;
            ok = st.state == shadow::EngineState::Running && r.problem.empty() && (clean ? diff.empty() : !diff.empty());
            seen = clean ? (diff.empty() ? "= the C++ engine's reference" : "DIFFERS from the reference")
                         : (diff.empty() ? "NOT SEEN by the reference" : "the engine ran on, the session differs from the C++ engine's reference");
        }
        // A restart must be for the fault injected, not for another reason.
        if (c.expect == Restarted && st.reason.find(k == 1 ? "another configuration" : "panicked") == std::string::npos) {
            ok = false;
            seen += "  (not for the injected fault)";
        }
        std::printf("  %-46s %s%s\n", c.name, seen.c_str(), ok ? "" : "  <-- unexpected");
        if (!ok) ++missed;
    }
    std::printf("host sensitivity: %s\n", missed ? "FAILED" : "every injected fault handled as specified");
    return missed ? 1 : 0;
}

// ── The runtime's data path (RUST_PLAN.md P7D; P7D_PLAN.md §4 V2) ───────────────────────────
//
// After every frame of every session, the runtime's decisions: its real code (vigil_runtime:
// chat_language.h, alerts.h) on the Rust engine's query answers — the chat alerts (JSON with and
// without the report click, legacy) in dispatch order, the briefing clock and line, the highlight style
// of every entity under several settings, the hook trigger, /vigil <player> lookups, the records note —
// folded per session and checked against the frozen outputs. Until the P7D completion the pre-switch
// code on the C++ view produced every one of them too, output by output; the frozen outputs (written by
// the switch release and checked equal to the view's then) now stand alone.

// The identity tools, offline: some players nicked — with a real name, one candidate, two, or none.
bool fakeNicks(const std::string& key, game::NickInfo& out) {
    const std::uint64_t h = fnvOf(key);
    if (h % 3 != 0) return false;
    out.nicked = true;
    switch ((h / 3) % 4) {
        case 0: out.realName = "Real" + std::to_string(h % 97); break;
        case 1: out.candidates = {"Cand" + std::to_string(h % 89)}; break;
        case 2: out.candidates = {"CandA", "CandB"}; break;
        default: break;
    }
    return true;
}

std::uint32_t bitsOfFloat(float f) {
    std::uint32_t b = 0;
    std::memcpy(&b, &f, sizeof b);
    return b;
}

// The theme's colors, offline: a function of the confidence's every bit.
void fakeColors(float confidence, int& severityRgb, int& verdictRgb) {
    const std::uint32_t b = bitsOfFloat(confidence);
    severityRgb = static_cast<int>(b & 0xFFFFFFu);
    verdictRgb = static_cast<int>(((b >> 8) ^ 0x5A5A5Au) & 0xFFFFFFu);
}

std::string styleText(bool shown, const HighlightStyle& s) {
    if (!shown) return "none";
    char buf[160];
    std::snprintf(buf, sizeof buf, "rgb=%06x ring=%06x fill=%08x marker=%d tier=%d conf=%08x confirmed=%d verdict=%06x", s.rgb, s.ringRgb,
                  bitsOfFloat(s.fillAlpha), s.marker ? 1 : 0, s.tier, bitsOfFloat(s.confidence), s.confirmed ? 1 : 0, s.verdictRgb);
    return buf;
}

std::string lowerOf(std::string s) {
    for (char& c : s) {
        if (c >= 'A' && c <= 'Z') c = static_cast<char>(c - 'A' + 'a');
    }
    return s;
}

struct RuntimeCheck {
    std::uint64_t seq = 0;   // the dispatcher's cursor (Runtime::alertSeq_)
    game::BriefingClock clock;
    Fold fold;
    std::size_t frames = 0, alerts = 0, briefings = 0, styles = 0, triggers = 0, lookups = 0;
    std::size_t dues = 0, named = 0, drawn = 0, found = 0;   // coverage: clocks fired, lines naming players, styles drawn, lookups found
    std::uint64_t outputs = 0;
    std::string problem;

    // One output of the runtime, folded (the frozen outputs hold the fold of every session).
    void out(const std::string& now) {
        fold.add(fnvOf(now));
        ++outputs;
    }

    // Top of the pump, after the host events: a fresh session's sequence may start again
    // (Runtime::followEngine's rule; after a reset the runtime takes the state's sequence, the same).
    void beforeFrame(shadow::EngineHost& host) {
        if (!host.running()) return;
        seq = std::min(seq, host.queryState().alertSeq);
    }

    void afterFrame(shadow::EngineHost& host, std::size_t f) {
        if (!host.running()) return;
        const shadow::RuntimeState& state = host.queryState();
        ++frames;
        if (f == 0) out(std::string(state.marksReadOnly ? "read-only: " : "writable: ") + state.marksLoadNote);
        // Chat alerts: Runtime::dispatchAlerts.
        std::vector<std::string> now;
        if (state.alertSeq > seq) {
            for (const shadow::RuntimeAlert& a : host.queryAlerts(seq)) {
                if (a.seq <= seq) continue;
                seq = a.seq;
                const game::ChatMarks cm = game::alertMarks(a);
                now.push_back(game::buildAlertJson(a, true, cm) + "\n" + game::buildAlertJson(a, false, cm) + "\n" + game::buildAlertLegacy(a, cm));
            }
        }
        out(std::to_string(now.size()));
        for (const std::string& a : now) out(a);
        alerts += now.size();
        // The match briefing: its clock every frame; its line when due, and every fifth frame.
        const std::vector<shadow::RuntimePlayer>& players = host.queryPlayers();
        const bool due = clock.due(state);
        out(due ? "due" : "-");
        dues += due ? 1 : 0;
        if (due || f % 5 == 0) {
            const std::string line = game::briefingLine(game::buildBriefing(players, fakeNicks));
            out(line);
            ++briefings;
            named += line.empty() ? 0 : 1;
        }
        // The world highlight: every entity (and one no player has) under several settings.
        static const game::HighlightSettings variants[] = {
            {50.f, true, true, true}, {10.f, false, false, true}, {100.f, true, true, false}, {85.f, true, false, true}, {64.5f, false, true, false}};
        std::vector<int> ids;
        for (const shadow::RuntimePlayer& p : players) ids.push_back(p.entityId);
        ids.push_back(-77777);
        for (const game::HighlightSettings& hs : variants) {
            for (int id : ids) {
                HighlightStyle a;
                const bool sa = game::highlightStyle(players, id, hs, fakeColors, a);
                out(styleText(sa, a));
                ++styles;
                drawn += sa ? 1 : 0;
            }
            const shadow::RuntimePlayer* t = game::highlightTrigger(players, hs.threshold, hs.confirmedToo);
            out(t ? t->key + " " + t->name : std::string());
            ++triggers;
        }
        // /vigil <player>: every player's name, and one no one has, every seventh frame.
        if (f % 7 == 0) {
            std::vector<std::string> names;
            for (const shadow::RuntimePlayer& p : players) names.push_back(lowerOf(p.name));
            names.push_back("nobody-by-this-name");
            for (const std::string& n : names) {
                const std::string key = game::resolvePlayer(players, n);
                out(key);
                ++lookups;
                found += key.empty() ? 0 : 1;
            }
        }
    }
};

std::string runtimeLine(const std::string& name, const RuntimeCheck& c) {
    char buf[512];
    std::snprintf(buf, sizeof buf, "runtime %s frames=%zu alerts=%zu briefings=%zu styles=%zu outputs=%llu fold=%016llx", name.c_str(), c.frames,
                  c.alerts, c.briefings, c.styles, static_cast<unsigned long long>(c.outputs), static_cast<unsigned long long>(c.fold.h));
    return buf;
}

int runRuntime(int count, std::uint64_t seed, const std::string& tracePath, const std::string& expectPath, const std::string& out) {
    std::map<std::string, std::string> expected;
    if (!expectPath.empty()) {
        std::string text;
        if (!readText(expectPath, text)) { std::printf("cannot read the runtime outputs %s\n", expectPath.c_str()); return 2; }
        std::size_t pos = 0;
        while (pos < text.size()) {
            std::size_t nl = text.find('\n', pos);
            if (nl == std::string::npos) nl = text.size();
            std::string line = text.substr(pos, nl - pos);
            pos = nl + 1;
            if (!line.empty() && line.back() == '\r') line.pop_back();
            if (line.rfind("runtime ", 0) != 0) continue;
            const std::size_t sp = line.find(' ', 8);
            expected[line.substr(8, sp - 8)] = line;
        }
        std::printf("runtime outputs: %zu sessions (%s)\n", expected.size(), expectPath.c_str());
    }
    std::vector<Session> sessions;
    if (!fixedSessions(tracePath, sessions)) return 2;
    shadow::EngineHost probe;
    probe.initialize();
    const std::size_t fixed = sessions.size();
    std::string text = "# VigilShadow runtime outputs, format 1: the runtime's decisions on the Rust engine's queries (seed " + std::to_string(seed) + ")\n";
    int failed = 0;
    std::size_t matched = 0, missing = 0, frames = 0, alerts = 0, briefings = 0, styles = 0, triggers = 0, lookups = 0;
    std::size_t dues = 0, named = 0, drawn = 0, found = 0;
    std::uint64_t outputs = 0, queries = 0;
    for (std::size_t i = 0; i < fixed + static_cast<std::size_t>(count); ++i) {
        const Session s = i < fixed ? sessions[i] : generatedSession(seed, static_cast<int>(i - fixed), probe.schemaPtr());
        RuntimeCheck c;
        HostSetup h;
        h.dir = g_work / "host" / "runtime";
        h.beforeFrame = [&c](shadow::EngineHost& host, std::size_t) { c.beforeFrame(host); };
        h.afterFrame = [&c](shadow::EngineHost& host, std::size_t f) { c.afterFrame(host, f); };
        const HostRun r = runHost(s, h);
        frames += c.frames;
        alerts += c.alerts;
        briefings += c.briefings;
        styles += c.styles;
        triggers += c.triggers;
        lookups += c.lookups;
        dues += c.dues;
        named += c.named;
        drawn += c.drawn;
        found += c.found;
        outputs += c.outputs;
        queries += r.status.queries;
        const std::string line = runtimeLine(s.name, c);
        text += line + "\n";
        std::string why = hostVerdict(r);
        if (why.empty() && c.frames != s.frames.size()) why = "the runtime ran " + std::to_string(c.frames) + " of " + std::to_string(s.frames.size()) + " frames";
        if (why.empty() && !expectPath.empty()) {
            auto it = expected.find(s.name);
            if (it == expected.end()) ++missing;
            else if (it->second != line) why = "differs from the frozen runtime outputs\n     frozen: " + it->second + "\n     now:    " + line;
            else ++matched;
        }
        if (!why.empty()) {
            std::printf("runtime %s: %s\n", s.name.c_str(), why.c_str());
            if (++failed >= 5) break;
        }
        if (i >= fixed && (i - fixed + 1) % 250 == 0) std::printf("  %zu/%d generated sessions\n", i - fixed + 1, count);
    }
    std::printf("runtime: %zu fixed + %d generated sessions (seed %llu), %zu frames; %llu outputs compared — %zu chat alerts (3 forms each), "
                "%zu briefing lines (%zu naming players; the clock fired %zu times), %zu highlight styles (%zu drawn), %zu hook triggers, "
                "%zu /vigil lookups (%zu found); %llu queries answered by the Rust engine: %s\n",
                fixed, count, static_cast<unsigned long long>(seed), frames, static_cast<unsigned long long>(outputs), alerts, briefings, named,
                dues, styles, drawn, triggers, lookups, found, static_cast<unsigned long long>(queries),
                failed ? "PROBLEMS" : "the runtime ran on the Rust engine's queries");
    if (!expectPath.empty()) {
        std::printf("runtime against the frozen outputs: %zu sessions identical%s\n", matched,
                    missing ? (", " + std::to_string(missing) + " not in the file").c_str() : "");
        if (missing && !failed) {
            std::printf("runtime: the frozen outputs lack sessions\n");
            failed = 1;
        }
    }
    if (!out.empty()) {
        if (!writeText(out, text)) { std::printf("cannot write %s\n", out.c_str()); return 1; }
        std::printf("runtime outputs: %zu sessions -> %s\n", fixed + static_cast<std::size_t>(count), out.c_str());
    }
    std::error_code ec;
    fs::remove_all(g_work / "host" / "runtime", ec);
    return failed ? 1 : 0;
}

// ── Cost ─────────────────────────────────────────────────────────────────────────────────────

double percentile(std::vector<double> v, double p) {
    if (v.empty()) return 0.0;
    std::sort(v.begin(), v.end());
    const std::size_t i = std::min(v.size() - 1, static_cast<std::size_t>(p * static_cast<double>(v.size() - 1) + 0.5));
    return v[i];
}

int runHostBench(int count, std::uint64_t seed) {
    shadow::EngineHost probe;
    probe.initialize();
    std::vector<Session> sessions;
    for (int i = 0; i < count; ++i) sessions.push_back(generatedSession(seed, i, probe.schemaPtr()));
    bool within = true;
    // Twice: the engine's compute alone (no data folder: the budget applies here), then the product
    // as it runs, with the journal, history, marks and log files (reported; disk-bound and noisy).
    for (const bool files : {false, true}) {
        double best = 1e300;
        std::vector<double> bestSamples;
        for (int round = 0; round < 3; ++round) {
            std::vector<double> all;
            for (const Session& s : sessions) {
                HostSetup h;
                h.timing = true;
                h.files = files;
                h.dir = g_work / "host" / "bench";
                const HostRun r = runHost(s, h);
                all.insert(all.end(), r.frameMicros.begin(), r.frameMicros.end());
            }
            double sum = 0.0;
            for (double v : all) sum += v;
            const double avg = all.empty() ? 0.0 : sum / static_cast<double>(all.size());
            if (avg < best) { best = avg; bestSamples = all; }
        }
        std::printf("bench (%s): %d generated sessions, best of 3 rounds, per frame (host.frame: all the engine work of a pump)\n",
                    files ? "with the data folder: journal, history, marks, log" : "compute only, no data folder", count);
        std::printf("  %-36s avg %8.2f us  p50 %8.2f  p99 %8.2f  max %9.2f\n", "the Rust engine through the host", best,
                    percentile(bestSamples, 0.5), percentile(bestSamples, 0.99), percentile(bestSamples, 1.0));
        if (files) continue;
        within = best <= 250.0 && percentile(bestSamples, 0.99) <= 1000.0;
        std::printf("  budget (compute: avg <= 250 us, p99 <= 1 ms per frame): %s\n", within ? "within" : "EXCEEDED");
    }
    return within ? 0 : 1;
}

std::string hexOf(const std::string& s) {
    static const char* digits = "0123456789abcdef";
    std::string out;
    out.reserve(s.size() * 2 + 1);
    for (unsigned char c : s) { out += digits[c >> 4]; out += digits[c & 15]; }
    return out.empty() ? std::string("=") : out;   // "=": empty ("-": absent)
}

int runPlans(int count, std::uint64_t seed, const std::string& tracePath) {
    std::vector<Session> sessions;
    if (!fixedSessions(tracePath, sessions)) return 2;
    shadow::EngineHost probe;
    probe.initialize();
    _setmode(_fileno(stdout), _O_BINARY);
    const std::size_t fixed = sessions.size();
    for (std::size_t i = 0; i < fixed + static_cast<std::size_t>(count); ++i) {
        const Session s = i < fixed ? sessions[i] : generatedSession(seed, static_cast<int>(i - fixed), probe.schemaPtr());
        std::string out = "session " + s.name + "\nmarks " + (s.marks.empty() ? "-" : hexOf(s.marks)) + "\nhistory " +
                          (s.hasHistory ? hexOf(s.history) : "-") + "\n";
        for (const auto& c : s.configs) out += "config " + std::to_string(c.first) + " " + hexOf(configToJson(c.second, -1)) + "\n";
        for (const Event& e : s.events) {
            out += "event " + std::to_string(e.frame) + " " + std::to_string(static_cast<int>(e.kind)) + " " + std::to_string(e.action) + " " +
                   hexOf(e.key) + " " + hexOf(e.name) + "\n";
        }
        out += "frames " + std::to_string(s.frames.size()) + "\n";
        for (const WorldFrame& f : s.frames) out += traceFrameLine(f) + "\n";
        if (std::fwrite(out.data(), 1, out.size(), stdout) != out.size()) return 1;
    }
    std::fputs("end\n", stdout);
    return std::fflush(stdout) == 0 ? 0 : 1;
}

int usage() {
    std::printf("usage: VigilShadow (--trace <f> | --primary | --reference <out> | --restart | --host-sensitivity | --host-bench | --all |\n"
                "                    --runtime [--runtime-expect <runtime-outputs.txt>] | --runtime-reference <out> | --plans)\n"
                "                   [--count N] [--seed S] [--expect <host-sessions.txt>] [--work <dir>]\n"
                "                   [--marks <f>] [--config <f>] [--history <f>]   (with --trace)\n");
    return 2;
}

}  // namespace

int main(int argc, char** argv) {
    std::string mode, trace, referenceOut, expect, runtimeExpect, runtimeOut;
    int count = 1000;
    std::uint64_t seed = 20261127;
    for (int i = 1; i < argc; ++i) {
        const std::string a = argv[i];
        if (a == "--trace" && i + 1 < argc) { trace = argv[++i]; if (mode.empty()) mode = "trace"; }
        else if (a == "--primary" || a == "--restart" || a == "--host-sensitivity" || a == "--host-bench" || a == "--all" || a == "--runtime" || a == "--plans") mode = a.substr(2);
        else if (a == "--reference" && i + 1 < argc) { mode = "reference"; referenceOut = argv[++i]; }
        else if (a == "--runtime-reference" && i + 1 < argc) { mode = "runtime"; runtimeOut = argv[++i]; }
        else if (a == "--runtime-expect" && i + 1 < argc) runtimeExpect = argv[++i];
        else if (a == "--expect" && i + 1 < argc) expect = argv[++i];
        else if (a == "--count" && i + 1 < argc) count = std::atoi(argv[++i]);
        else if (a == "--seed" && i + 1 < argc) seed = std::strtoull(argv[++i], nullptr, 10);
        else if (a == "--work" && i + 1 < argc) g_work = argv[++i];
        else if (a == "--marks" && i + 1 < argc) g_marksFile = argv[++i];
        else if (a == "--config" && i + 1 < argc) g_configFile = argv[++i];
        else if (a == "--history" && i + 1 < argc) g_historyFile = argv[++i];
        else return usage();
    }
    if (mode.empty()) return usage();
    if (!expect.empty() && !loadReference(expect)) return 2;
    if (mode == "trace") return runTrace(trace);
    if (mode == "primary") return runPrimary(count, seed, trace);
    if (mode == "reference") return runReference(count, seed, trace, referenceOut);
    if (mode == "restart") return runRestart(count, seed);
    if (mode == "host-sensitivity") return runHostSensitivity(trace);
    if (mode == "host-bench") return runHostBench(count, seed);
    if (mode == "runtime") return runRuntime(count, seed, trace, runtimeExpect, runtimeOut);
    if (mode == "plans") return runPlans(count, seed, trace);
    int rc = 0;
    if (!trace.empty()) rc |= runTrace(trace);
    rc |= runPrimary(count, seed, trace);
    rc |= runRestart(std::min(count, 100), seed);
    rc |= runHostSensitivity(trace);
    std::error_code ec;
    fs::remove_all(g_work / "host", ec);
    return rc ? 1 : 0;
}
