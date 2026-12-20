// The engine host and the C ABI as Vigil.dll builds them (RUST_PLAN.md P4, P5;
// P5_COMPLETION_PLAN.md V8; since the P7D completion, P7D_COMPLETION_PLAN.md V3).
//
// Links vigil_shadow and vigil_runtime.lib. The offline runs over the corpus and generated sessions are
// tools/shadow/shadow.cpp; these tests cover the host's own behavior: the start checks, the user's
// files, one writer per file, restart, stop, an engine that cannot start, a configuration changed
// behind the host, the runtime's queries, the marks edits and parity readouts of ABI 8, ABI refusals
// and panics. Since the P7D completion nothing on the C++ side holds a copy of the engine's state: what
// these tests read, they read from the Rust engine.

#include "../src/core/json.h"
#include "../src/core/log.h"
#include "../src/detection/trace.h"
#include "../src/shadow/host.h"
#include "../src/shadow/vigil_rs.h"
#include "test_framework.h"

#include <cstring>
#include <filesystem>
#include <fstream>
#include <functional>
#include <iterator>
#include <limits>

using namespace vigil;
using namespace vigil::detection;
using namespace vigil::shadow;

namespace {

namespace fs = std::filesystem;

std::vector<WorldFrame> golden() {
    TraceHeader h;
    std::vector<WorldFrame> frames;
    std::string error;
    readTrace(std::string(VIGIL_TRACE_DIR) + "/golden-arena.vtrace", h, frames, error);
    return frames;
}

fs::path tempDir(const char* name) {
    const char* t = std::getenv("TEMP");
    const fs::path p = fs::path(t ? t : ".") / name;
    std::error_code ec;
    fs::remove_all(p, ec);
    fs::create_directories(p, ec);
    return p;
}

std::string readAll(const fs::path& p) {
    std::ifstream in(p, std::ios::binary);
    return std::string((std::istreambuf_iterator<char>(in)), std::istreambuf_iterator<char>());
}

std::size_t countOf(const std::string& text, const std::string& what) {
    std::size_t n = 0;
    for (std::size_t at = text.find(what); at != std::string::npos; at = text.find(what, at + 1)) ++n;
    return n;
}

VigilRsStr view(const std::string& s) { return {reinterpret_cast<const std::uint8_t*>(s.data()), s.size()}; }

HostFiles filesIn(const fs::path& dir) {
    HostFiles f;
    f.historyPath = (dir / "history" / "players.json").string();
    f.marksPath = (dir / "history" / "marks.json").string();
    f.journalDirectory = (dir / "sessions").string();
    return f;
}

RustEngine::MarkEdit edit(std::uint32_t op, const std::string& key, const std::string& name, bool on = true) {
    RustEngine::MarkEdit e;
    e.op = op;
    e.key = key;
    e.name = name;
    e.on = on;
    return e;
}

// A Rust marks store on the user's marks file in `dir` (what the interface's standby store is when no
// engine runs: vigil-app App::standby; the next game start's engine loads the file the same way).
bool marksStore(const fs::path& dir, RustEngine& store) {
    return store.create() && store.setPaths(std::string(), (dir / "history" / "marks.json").string(), std::string());
}

// The user's marks file before Vigil starts, made by the Rust marks store as the interface makes it.
void writeUsersMarks(const fs::path& dir) {
    std::error_code ec;
    fs::create_directories(dir / "history", ec);
    RustEngine store;
    EXPECT(marksStore(dir, store), "a marks store: %s", store.failure().c_str());
    RustEngine::MarkEdit confirm = edit(VIGIL_RS_EDIT_CONFIRM, "00000000-0000-4000-8000-0000000000aa", "Alpha");
    confirm.reasons = {"Reach"};
    confirm.confidence = 72.5f;
    RustEngine::MarkEdit later;
    later.op = VIGIL_RS_EDIT_ADD_BY_NAME;
    later.name = "Later";
    later.kind = VIGIL_RS_MARK_WATCH;
    EXPECT(store.editMarks(confirm) && store.editMarks(edit(VIGIL_RS_EDIT_EXEMPT, "name:Friend", "Friend")) && store.editMarks(later),
           "the user's marks are written");
}

std::uint64_t fileMarksDigest(const fs::path& dir) {
    RustEngine store;
    std::uint64_t d = 0;
    if (!marksStore(dir, store) || !store.digest(VIGIL_RS_DIGEST_MARKS, 0, d)) return 0;
    return d;
}

struct HostResult {
    HostStatus status;
    std::string dump;               // the Rust engine's full state after the last frame ("" when none ran)
    std::uint64_t generation = 0;
    double lastTimeMs = 0.0;        // the last frame the engine ran
    int detections = 0;
};

int detectionsOf(RustEngine& rust) {
    std::string summary;
    int detections = 0;
    if (rust.parity(VIGIL_RS_PARITY_SUMMARY, "t", summary)) {
        if (const char* p = std::strstr(summary.c_str(), " detections=")) std::sscanf(p, " detections=%d", &detections);
    }
    return detections;
}

// The golden trace through an engine host, as game/runtime.cpp drives it; `before(host, i)` runs
// before frame i (host events, faults); `setup(host)` before the start. `initialize` false: the host
// never read the declaration (as when the library is of another ABI).
HostResult runHost(const fs::path& dir, const std::function<void(EngineHost&, std::size_t)>& before = {}, int restarts = 1,
                   const std::function<void(EngineHost&)>& setup = {}, bool initialize = true) {
    const auto frames = golden();
    log::init((dir / "logs").string());
    EngineHost host;
    if (initialize) host.initialize();
    if (setup) setup(host);
    HostOptions o;
    o.restarts = restarts;
    host.start(filesIn(dir), o, frames.front().timeMs);
    for (std::size_t i = 0; i < frames.size(); ++i) {
        if (before) before(host, i);
        host.frame(frames[i]);
    }
    HostResult r;
    if (host.running()) {
        r.dump = host.rust().dump();
        r.lastTimeMs = host.queryState().lastTimeMs;
        r.detections = detectionsOf(host.rust());
    }
    r.generation = host.engineGeneration();
    host.shutdown();
    r.status = host.status();
    log::init("");
    return r;
}

// A panic inside the Rust engine's guard (the test entry) after the next Rust call from frame i on.
std::function<void(EngineHost&, std::size_t)> panicAt(std::vector<std::size_t> frames, int& armed) {
    return [frames, &armed](EngineHost& host, std::size_t i) {
        for (std::size_t f : frames) {
            if (i != f) continue;
            armed = 1;
            host.afterRustCall = [&armed](RustEngine& rust) {
                if (armed > 0) { --armed; rust.selftestPanic(); }
            };
        }
    };
}

void hostRunsTheRustEngine() {
    const fs::path dir = tempDir("vigil-host-run");
    const HostResult r = runHost(dir);
    EXPECT(r.status.state == EngineState::Running && r.status.reason.empty(), "the Rust engine runs: %s", r.status.reason.c_str());
    EXPECT(r.status.frames == 600 && r.lastTimeMs == golden().back().timeMs, "every frame ran (%llu)", static_cast<unsigned long long>(r.status.frames));
    EXPECT(!r.dump.empty() && r.dump.rfind("engine tick=", 0) == 0, "its full state reads through the C ABI");
    EXPECT(r.detections > 0, "the golden arena's hopper is detected (%d)", r.detections);
    EXPECT(r.status.abi == VIGIL_RS_ABI_VERSION && r.status.rustBuild.find("C ABI " + std::to_string(VIGIL_RS_ABI_VERSION)) != std::string::npos,
           "status carries the build");
    const std::string log = readAll(dir / "logs" / "runtime.log");
    EXPECT(log.find("the Rust engine stopped with the game (600 frames, " + std::to_string(r.status.queries) + " runtime queries, 0 restarts)") !=
               std::string::npos,
           "the game-close line");
}

void hostKeepsTheUsersFiles() {
    const fs::path dir = tempDir("vigil-host-marks");
    writeUsersMarks(dir);
    const std::string before = readAll(dir / "history" / "marks.json");
    EXPECT(!before.empty(), "a marks file to start from");
    const std::uint64_t loaded = fileMarksDigest(dir);
    std::string afterStart;
    std::uint64_t engineMarks = 0;
    const HostResult r = runHost(dir, [&](EngineHost& host, std::size_t i) {
        if (i == 0) {
            afterStart = readAll(dir / "history" / "marks.json");
            host.rust().digest(VIGIL_RS_DIGEST_MARKS, 0, engineMarks);
        }
        if (i == 100) {   // an edit in the interface: on the engine itself (ABI 8)
            EXPECT(host.rust().editMarks(edit(VIGIL_RS_EDIT_WATCH, "name:Edited", "Edited")), "the edit is taken");
            host.noteExternalChange();
        }
    });
    EXPECT(afterStart == before, "starting the Rust engine leaves the marks file as it was");
    EXPECT(engineMarks == loaded && loaded != 0, "the engine holds the marks of the file");
    const std::string end = readAll(dir / "history" / "marks.json");
    EXPECT(end.find("\"name:Edited\"") != std::string::npos && end.find("\"name:Friend\"") != std::string::npos &&
               end.find("\"user:later\"") != std::string::npos,
           "the edit was saved by the Rust engine, nothing lost");
    EXPECT(r.status.state == EngineState::Running, "%s", r.status.reason.c_str());
    // The same edit by the interface's standby store (no engine) on the same file: the same marks.
    const fs::path cdir = tempDir("vigil-host-marks-standby");
    fs::create_directories(cdir / "history");
    std::ofstream(cdir / "history" / "marks.json", std::ios::binary) << before;
    {
        RustEngine store;
        EXPECT(marksStore(cdir, store) && store.editMarks(edit(VIGIL_RS_EDIT_WATCH, "name:Edited", "Edited")), "the standby store takes it");
    }
    EXPECT(fileMarksDigest(dir) == fileMarksDigest(cdir), "the marks the standby store writes for the same edit (wall-clock times aside)");
}

void oneWriterPerFile() {
    const fs::path dir = tempDir("vigil-host-writer");
    const HostResult r = runHost(dir);
    const std::string log = readAll(dir / "logs" / "detections.log");
    EXPECT(countOf(log, "DETECTION ") == static_cast<std::size_t>(r.detections) && r.detections > 0,
           "each detection logged once (%zu lines, %d detections)", countOf(log, "DETECTION "), r.detections);
    std::size_t journals = 0;
    std::string journal;
    for (const auto& e : fs::directory_iterator(dir / "sessions")) { ++journals; journal = readAll(e.path()); }
    EXPECT(journals == 1 && countOf(journal, "\"type\":\"detection\"") == static_cast<std::size_t>(r.detections), "one journal, every detection in it");
    EXPECT(fs::exists(dir / "history" / "players.json"), "the history was written by the Rust engine");
}

void failedEngineRestarts() {
    const fs::path dir = tempDir("vigil-host-restart");
    const HostResult clean = runHost(dir / "clean");
    int armed = 0;
    const HostResult r = runHost(dir / "panic", panicAt({300}, armed));
    EXPECT(r.status.state == EngineState::Restarted && r.status.restarts == 1 && r.status.reason.find("panicked") != std::string::npos,
           "a fresh Rust engine took over: %s", r.status.reason.c_str());
    EXPECT(r.generation == 1, "the interface is told to follow it (generation %llu)", static_cast<unsigned long long>(r.generation));
    EXPECT(r.lastTimeMs == golden().back().timeMs && r.status.frames == 600, "it ran every later frame (%llu)",
           static_cast<unsigned long long>(r.status.frames));
    EXPECT(!r.dump.empty() && r.dump != clean.dump, "with a new session (frames 301-600)");
    std::size_t journals = 0;
    for (const auto& e : fs::directory_iterator(dir / "panic" / "sessions")) { (void)e; ++journals; }
    EXPECT(journals == 2, "the new session has its own journal (%zu files)", journals);
    EXPECT(readAll(dir / "panic" / "history" / "marks.json") == readAll(dir / "clean" / "history" / "marks.json"), "the marks file is untouched");
}

void secondFailureStops() {
    const fs::path dir = tempDir("vigil-host-stop");
    writeUsersMarks(dir);
    int armed = 0;
    const auto panics = panicAt({200, 400}, armed);
    std::uint64_t framesAtStop = 0;
    std::size_t playersAfterStop = 7;
    const HostResult r = runHost(dir, [&](EngineHost& host, std::size_t i) {
        panics(host, i);
        if (i == 401) {
            framesAtStop = host.status().frames;
            playersAfterStop = host.queryPlayers().size();
        }
        if (i == 450) {
            // The interface, after the stop: no engine, so its standby store saves the edit.
            EXPECT(!host.running() && host.rust().handle() == nullptr, "no engine to edit");
            RustEngine standby;
            EXPECT(marksStore(dir, standby) && standby.editMarks(edit(VIGIL_RS_EDIT_WATCH, "name:AfterStop", "AfterStop")), "the standby store takes it");
        }
    });
    EXPECT(r.status.state == EngineState::Stopped && r.status.restarts == 1, "the second failure stopped it: %s", r.status.reason.c_str());
    EXPECT(r.status.frames == framesAtStop && framesAtStop < 600, "no frame ran after the stop (%llu)", static_cast<unsigned long long>(framesAtStop));
    EXPECT(playersAfterStop == 0, "the runtime reads no players once no engine runs");
    const std::string end = readAll(dir / "history" / "marks.json");
    EXPECT(end.find("\"name:AfterStop\"") != std::string::npos && end.find("\"name:Friend\"") != std::string::npos,
           "an edit after the stop is saved by the standby store, nothing lost");
    const std::string log = readAll(dir / "logs" / "runtime.log");
    EXPECT(log.find("the Rust engine stopped (") != std::string::npos, "the stop is logged");
}

void engineThatCannotStart() {
    const fs::path dir = tempDir("vigil-host-unavailable");
    writeUsersMarks(dir);
    // No declaration (a library of another ABI): no Rust engine starts.
    const HostResult r = runHost(dir, [&](EngineHost& host, std::size_t i) {
        if (i == 10) {
            EXPECT(!host.running() && host.queryPlayers().empty() && host.queryState().alertSeq == 0, "the runtime reads nothing");
            RustEngine standby;   // the Records: the interface's standby store
            EXPECT(marksStore(dir, standby) && standby.editMarks(edit(VIGIL_RS_EDIT_WATCH, "name:Edited", "Edited")), "the standby store takes it");
        }
    }, 1, {}, false);
    EXPECT(r.status.state == EngineState::Unavailable && r.status.reason.find("could not start") != std::string::npos,
           "unavailable: %s", r.status.reason.c_str());
    EXPECT(r.status.frames == 0 && r.detections == 0, "no detection in this game start");
    const std::string end = readAll(dir / "history" / "marks.json");
    EXPECT(end.find("\"name:Edited\"") != std::string::npos && end.find("\"user:later\"") != std::string::npos,
           "the Records work: the user's marks loaded and an edit saved");
}

// A Rust engine running another configuration than the one it was given (changed behind the host's
// back): the host checks the configuration's digest after every call and replaces the engine; a fault
// that every engine shows stops it.
void foreignConfigurationRestarts() {
    const fs::path dir = tempDir("vigil-host-foreign-config");
    int state = 0;
    const HostResult r = runHost(dir / "once", [&](EngineHost& host, std::size_t i) {
        if (i == 200) {
            EngineConfig c = host.config();
            c.set(host.schema().find("general.monitoring"), 0.0);
            state = 1;
            host.afterRustCall = [&state, c](RustEngine& rust) { if (state == 1) { state = 2; rust.setConfig(c); } };
        }
    });
    EXPECT(r.status.state == EngineState::Restarted && r.status.reason.find("another configuration") != std::string::npos,
           "found after the call and replaced: %s", r.status.reason.c_str());
    EXPECT(r.status.frames == 600, "the fresh engine ran every later frame");
    const HostResult b = runHost(dir / "always", [&](EngineHost& host, std::size_t i) {
        if (i == 200) {
            EngineConfig c = host.config();
            c.set(host.schema().find("general.monitoring"), 0.0);
            host.afterRustCall = [c](RustEngine& rust) { rust.setConfig(c); };
        }
    });
    EXPECT(b.status.state == EngineState::Stopped && b.status.restarts == 1 && b.status.reason.find("another configuration") != std::string::npos,
           "every engine changed: restarted, then stopped: %s", b.status.reason.c_str());
}

void goldenWithHostEvents() {
    const fs::path dir = tempDir("vigil-host-events");
    const auto frames = golden();
    // A twin engine given the same calls directly: the host forwards the events exactly.
    RustEngine twin;
    EngineHost probe;
    probe.initialize();
    EXPECT(twin.create() && twin.checkSchema(probe.schema()) && twin.setConfig(probe.config()) && twin.resetSession(frames.front().timeMs),
           "a twin engine: %s", twin.failure().c_str());
    std::size_t playersBeforeReset = 0, playersAfterReset = 1, alertsAfterReset = 1;
    const HostResult r = runHost(dir, [&](EngineHost& host, std::size_t i) {
        // A world change the runtime reports directly and in the next frame, and a session reset.
        if (i == 200) {
            host.worldChanged();
            twin.worldChanged();
        }
        if (i == 450) {
            playersBeforeReset = host.queryPlayers().size();
            host.resetSession(frames[i].timeMs);
            twin.resetSession(frames[i].timeMs);
            playersAfterReset = host.queryPlayers().size();
            alertsAfterReset = host.queryAlerts(0).size();
        }
        twin.frame(frames[i]);
    });
    const HostResult plain = runHost(tempDir("vigil-host-events-plain"));
    EXPECT(r.status.state == EngineState::Running && r.status.frames == 600, "%s", r.status.reason.c_str());
    EXPECT(!r.dump.empty() && r.dump == twin.dump(), "the Rust engine after a world change and a reset = a twin given the same calls");
    EXPECT(r.dump != plain.dump, "the events changed the session");
    EXPECT(playersBeforeReset > 0 && playersAfterReset == 0 && alertsAfterReset == 0,
           "the reset starts a new session at once (players %zu, then %zu; alerts %zu)", playersBeforeReset, playersAfterReset, alertsAfterReset);
}

void configChangesReachRust() {
    const fs::path dir = tempDir("vigil-host-config");
    const HostResult r = runHost(dir, [](EngineHost& host, std::size_t i) {
        if (i == 100 || i == 400) {
            EngineConfig c = host.config();
            const ParamId mon = host.schema().find("general.monitoring");
            c.set(mon, c.b(mon) ? 0.0 : 1.0);
            const ParamId w = host.schema().find("checks.bhop.weight");
            if (w != kNoParam) c.set(w, c.value(w) * 1.5);
            host.setConfig(c);   // what the runtime's settings sync does at the top of a pump
        }
        if (i == 101) {
            std::uint64_t theirs = 0;
            host.rust().digest(VIGIL_RS_DIGEST_CONFIG, 0, theirs);
            EXPECT(theirs == configDigest(host.config()), "the Rust engine runs the host's configuration");
        }
    });
    EXPECT(r.status.state == EngineState::Running, "configuration changes mid-session: %s", r.status.reason.c_str());
}

// ── The runtime's queries (P7D_PLAN.md V1, V5, V6) ───────────────────────────────────────────

// What the runtime reads through the host after every frame is what the Rust engine answers that
// moment: a twin engine fed the same calls (and the same marks edit) answers the same, field by field.
void queriesReadTheRustEngine() {
    const fs::path dir = tempDir("vigil-host-queries");
    RustEngine twin;
    EngineHost probe;
    probe.initialize();
    EXPECT(twin.create() && twin.checkSchema(probe.schema()) && twin.setConfig(probe.config()), "a twin engine: %s", twin.failure().c_str());
    const auto frames = golden();
    twin.resetSession(frames.front().timeMs);
    std::size_t compared = 0, withAlerts = 0;
    std::string firstBad;
    const HostResult r = runHost(dir, [&](EngineHost& host, std::size_t i) {
        if (i > 0) {
            const RuntimeState& s = host.queryState();
            const std::vector<RuntimePlayer>& p = host.queryPlayers();
            const std::vector<RuntimeAlert> a = host.queryAlerts(0);
            std::string sb, pb, ab;
            RuntimeState ts;
            std::vector<RuntimePlayer> tp;
            std::vector<RuntimeAlert> ta;
            twin.query(VIGIL_RS_QUERY_STATE, 0, sb);
            twin.query(VIGIL_RS_QUERY_PLAYERS, 0, pb);
            twin.query(VIGIL_RS_QUERY_ALERTS, 0, ab);
            std::string d = decodeState(sb, ts) && decodePlayers(pb, tp) && decodeAlerts(ab, ta) ? "" : "a malformed record";
            ts.marksLoadNote = s.marksLoadNote;   // the twin has no marks file
            if (d.empty()) d = firstDifference(s, ts);
            if (d.empty()) d = firstDifference(p, tp);
            if (d.empty()) d = firstDifference(a, ta);
            if (!d.empty() && firstBad.empty()) firstBad = "frame " + std::to_string(i) + ": " + d;
            ++compared;
            if (!a.empty()) ++withAlerts;
        }
        if (i == 300) {   // an edit in the interface, on both
            const RustEngine::MarkEdit e = edit(VIGIL_RS_EDIT_WATCH, "name:Edited", "Edited");
            host.rust().editMarks(e);
            host.noteExternalChange();
            twin.editMarks(e);
        }
        twin.frame(frames[i]);
    });
    EXPECT(firstBad.empty(), "the runtime's reads are the Rust engine's (%s)", firstBad.c_str());
    EXPECT(compared == 599 && withAlerts > 0, "read after every frame (%zu), alerts among them (%zu)", compared, withAlerts);
    EXPECT(r.status.queries >= 3 * 599 && r.status.declaration == "rust", "%llu queries answered, declaration %s",
           static_cast<unsigned long long>(r.status.queries), r.status.declaration.c_str());
}

// The state and the players are read once per call (or external change): a second read between calls
// is the same answer without asking the engine again.
void queriesAreCachedPerCall() {
    const fs::path dir = tempDir("vigil-host-query-cache");
    bool same = false, fresh = false;
    std::uint64_t askedTwice = 0, askedAfterChange = 0;
    runHost(dir, [&](EngineHost& host, std::size_t i) {
        if (i != 300) return;
        const std::uint64_t q0 = host.status().queries;
        const std::vector<RuntimePlayer>* a = &host.queryPlayers();
        host.queryState();
        const std::uint64_t q1 = host.status().queries;
        const std::vector<RuntimePlayer>* b = &host.queryPlayers();
        host.queryState();
        askedTwice = host.status().queries - q1;
        same = a == b && !a->empty();
        host.noteExternalChange();
        host.queryPlayers();
        askedAfterChange = host.status().queries - q1 - askedTwice;
        fresh = q1 - q0 <= 2;
    });
    EXPECT(same && askedTwice == 0 && fresh, "a second read between calls asks nothing (%llu)", static_cast<unsigned long long>(askedTwice));
    EXPECT(askedAfterChange == 1, "an external change makes the next read ask again (%llu)", static_cast<unsigned long long>(askedAfterChange));
}

// A query on a poisoned engine answers none; the next call restarts it (P7D_PLAN.md §6, D1).
void queriesOnAFailedEngine() {
    const fs::path pdir = tempDir("vigil-host-query-poisoned");
    std::size_t poisonedPlayers = 7;
    std::uint64_t seqAfter = 1;
    const HostResult p = runHost(pdir, [&](EngineHost& host, std::size_t i) {
        if (i == 300) {
            host.rust().selftestPanic();
            host.noteExternalChange();
            poisonedPlayers = host.queryPlayers().size();
        }
        if (i == 301) seqAfter = host.queryState().alertSeq;
    });
    EXPECT(poisonedPlayers == 0 && p.status.state == EngineState::Restarted && p.generation == 1,
           "a poisoned engine answers none, then a fresh engine takes over (%s)", p.status.reason.c_str());
    EXPECT(seqAfter == 0, "its alerts start over");
}

// The declaration comes from the Rust engine and reads back exactly; the parser refuses what it must.
void declarationFromRust() {
    EngineHost host;
    host.initialize();
    const ConfigSchema& rust = host.schema();
    std::string doc, why;
    EXPECT(rustDeclaration(doc, why), "the library gives its declaration: %s", why.c_str());
    EXPECT(host.status().declaration == "rust" && schemaToJson(rust, 2) == doc && rust.size() > 100,
           "the host declares the Rust engine's parameters exactly (%zu)", rust.size());
    std::size_t predicates = 0;
    bool asked = true;
    for (std::size_t k = 0; k < rust.size(); ++k) {
        const ParamSpec& a = rust.params()[k];
        if (!a.warnWhen) continue;
        ++predicates;
        for (int i = -40; i <= 40; ++i) asked = asked && a.warnWhen(ParamView{i * 2.5}) == rustWarns(k, i * 2.5);
    }
    EXPECT(predicates > 0 && asked, "every warning predicate is the Rust engine's (%zu)", predicates);
    EXPECT(!rustWarns(1u << 30, 1.0), "an unknown parameter has no warning");
    ConfigSchema back;
    std::string error;
    EXPECT(schemaFromJson(doc, {}, back, error) && schemaToJson(back, 2) == doc, "the round trip is exact: %s", error.c_str());
    const std::string refused[] = {
        "", "[]", "{\"kind\":\"vigil-engine-config\",\"format\":1,\"parameters\":[]}", "{\"kind\":\"vigil-engine-schema\",\"format\":2,\"parameters\":[]}",
        "{\"kind\":\"vigil-engine-schema\",\"format\":1,\"parameters\":[{\"key\":\"a\",\"type\":\"bool\",\"default\":1}]}",
        "{\"kind\":\"vigil-engine-schema\",\"format\":1,\"parameters\":[{\"key\":\"a\",\"type\":\"text\",\"default\":true}]}",
        "{\"kind\":\"vigil-engine-schema\",\"format\":1,\"parameters\":[{\"key\":\"a\",\"type\":\"bool\",\"default\":true,\"label\":\"\",\"group\":\"\","
        "\"advanced\":false,\"tooltip\":\"\"},{\"key\":\"a\",\"type\":\"bool\",\"default\":true,\"label\":\"\",\"group\":\"\",\"advanced\":false,\"tooltip\":\"\"}]}",
        "{\"kind\":\"vigil-engine-schema\",\"format\":1,\"parameters\":[{\"key\":\"a\",\"type\":\"int\",\"default\":1,\"min\":0,\"max\":1,\"step\":1,"
        "\"decimals\":0.5,\"unit\":\"\",\"label\":\"\",\"group\":\"\",\"advanced\":false,\"tooltip\":\"\"}]}",
        "{\"kind\":\"vigil-engine-schema\",\"format\":1,\"parameters\":[{\"key\":\"a\",\"type\":\"choice\",\"default\":0,\"choices\":[1],"
        "\"label\":\"\",\"group\":\"\",\"advanced\":false,\"tooltip\":\"\"}]}",
        // A unit the declaration does not know (ParamRange::unit must stay valid for the process).
        "{\"kind\":\"vigil-engine-schema\",\"format\":1,\"parameters\":[{\"key\":\"a\",\"type\":\"int\",\"default\":1,\"min\":0,\"max\":1,\"step\":1,"
        "\"decimals\":0,\"unit\":\"furlongs\",\"label\":\"\",\"group\":\"\",\"advanced\":false,\"tooltip\":\"\"}]}",
    };
    std::size_t n = 0;
    for (const std::string& t : refused) {
        ConfigSchema s;
        if (!schemaFromJson(t, {}, s, error) && !error.empty()) ++n;
    }
    EXPECT(n == std::size(refused), "malformed declarations refused (%zu of %zu)", n, std::size(refused));
    ConfigSchema known;
    EXPECT(schemaFromJson("{\"kind\":\"vigil-engine-schema\",\"format\":1,\"parameters\":[{\"key\":\"a\",\"type\":\"int\",\"default\":1,\"min\":0,"
                          "\"max\":1,\"step\":1,\"decimals\":0,\"unit\":\"ticks\",\"label\":\"\",\"group\":\"\",\"advanced\":false,\"tooltip\":\"\"}]}",
                          {}, known, error) &&
               std::strcmp(known.spec(0).range.unit, "ticks") == 0,
           "the same parameter with a known unit is read: %s", error.c_str());
}

void abiChecks() {
    EXPECT(vigil_rs_abi_version() == VIGIL_RS_ABI_VERSION && VIGIL_RS_ABI_VERSION == 8u, "ABI %u", vigil_rs_abi_version());
    EXPECT(vigil_rs_panic_unwinds() == 1, "built with panic = unwind");
    const VigilRsStr info = vigil_rs_build_info();
    const std::string s(reinterpret_cast<const char*>(info.ptr), info.len);
    EXPECT(s.find("(Vigil Rust engine, C ABI " + std::to_string(VIGIL_RS_ABI_VERSION) + ")") != std::string::npos, "build info: %s", s.c_str());
    // create() compares the layout digest with this side's sizeof/offsetof.
    RustEngine r;
    EXPECT(r.create() && r.exists(), "starts: %s", r.failure().c_str());
    EXPECT(r.abi() == VIGIL_RS_ABI_VERSION && r.buildInfo() == s, "the wrapper carries the build");
}

// ABI 8: the user's marks edits through the C ABI, each the interface's own edit; the engine saves them
// and a fresh store reads the same marks back; a malformed record is refused and changes nothing.
void marksEditsThroughTheAbi() {
    const fs::path dir = tempDir("vigil-host-marks-edits");
    std::error_code ec;
    fs::create_directories(dir / "history", ec);
    RustEngine e;
    EXPECT(marksStore(dir, e), "an engine with a marks file: %s", e.failure().c_str());
    RustEngine::MarkEdit c = edit(VIGIL_RS_EDIT_CONFIRM, "00000000-0000-4000-8000-000000000002", "Bravo");
    c.reasons = {"Reach", "KillAura"};
    c.confidence = 81.25f;
    RustEngine::MarkEdit note = edit(VIGIL_RS_EDIT_NOTE, "00000000-0000-4000-8000-000000000002", "");
    note.note = std::string(600, 'n');
    RustEngine::MarkEdit reasons = edit(VIGIL_RS_EDIT_REASONS, "00000000-0000-4000-8000-000000000002", "");
    reasons.reasons = {"Speed"};
    RustEngine::MarkEdit delta, echo;
    delta.op = echo.op = VIGIL_RS_EDIT_ADD_BY_NAME;
    delta.name = "Delta";
    delta.kind = VIGIL_RS_MARK_WATCH;
    echo.name = "Echo";
    echo.kind = VIGIL_RS_MARK_EXEMPT;
    const RustEngine::MarkEdit edits[] = {
        edit(VIGIL_RS_EDIT_WATCH, "00000000-0000-4000-8000-000000000001", "Alpha"), c, note, reasons,
        edit(VIGIL_RS_EDIT_EXEMPT, "name:Charlie", "Charlie"), delta, echo,
        edit(VIGIL_RS_EDIT_CONFIRM, "00000000-0000-4000-8000-000000000003", "Foxtrot"),
        edit(VIGIL_RS_EDIT_UNCONFIRM, "00000000-0000-4000-8000-000000000003", ""),
        edit(VIGIL_RS_EDIT_REMOVE, "00000000-0000-4000-8000-000000000001", ""),
        edit(VIGIL_RS_EDIT_WATCH, "name:Golf", "Golf"),
    };
    std::size_t taken = 0;
    for (const auto& x : edits) taken += e.editMarks(x) ? 1 : 0;
    EXPECT(taken == std::size(edits), "every edit taken (%zu of %zu)", taken, std::size(edits));
    std::uint64_t held = 0;
    EXPECT(e.digest(VIGIL_RS_DIGEST_MARKS, 0, held) && held == fileMarksDigest(dir) && held != 0, "saved: a fresh store reads the same marks");
    const std::string file = readAll(dir / "history" / "marks.json");
    EXPECT(file.find("\"Delta\"") != std::string::npos && file.find("\"name:Charlie\"") != std::string::npos &&
               file.find("\"00000000-0000-4000-8000-000000000001\"") == std::string::npos,
           "the file holds them (the removed one gone)");
    // What each edit means, read from the saved file (the comparisons above read it through the same
    // ABI, so a wrong mapping of an operation would agree with itself).
    json::Value marks;
    const bool parsed = json::parse(file, marks);
    const json::Value& players = marks.get("players");
    const json::Value& bravo = players.get("00000000-0000-4000-8000-000000000002");
    const json::Value& charlie = players.get("name:Charlie");
    const json::Value& foxtrot = players.get("00000000-0000-4000-8000-000000000003");
    EXPECT(parsed && bravo.get("confirmed").asBool() && bravo.get("watch").asBool() && !bravo.get("exempt").asBool() &&
               bravo.get("reasons").size() == 1 && bravo.get("reasons").at(0).asString() == "Speed",
           "confirm (which also watches), then reasons replaced");
    EXPECT(charlie.get("exempt").asBool() && !charlie.get("watch").asBool() && !charlie.get("confirmed").asBool(), "exempt is exempt");
    const json::Value& golf = players.get("name:Golf");
    EXPECT(golf.get("watch").asBool() && !golf.get("exempt").asBool() && !golf.get("confirmed").asBool(), "watch is watch");
    EXPECT(!foxtrot.get("confirmed").asBool(), "unconfirm clears the confirmation");
    bool deltaWatched = false, echoExempt = false;
    for (const auto& kv : players.members()) {
        if (kv.second.get("name").asString() == "Delta") deltaWatched = kv.second.get("watch").asBool() && !kv.second.get("exempt").asBool();
        if (kv.second.get("name").asString() == "Echo") echoExempt = kv.second.get("exempt").asBool() && !kv.second.get("watch").asBool();
    }
    EXPECT(deltaWatched && echoExempt, "add by name: watch and exempt as asked");
    // Malformed records: refused, nothing changes.
    std::string rec(4, '\0');
    rec[0] = 1;   // op watch, then nothing
    EXPECT(vigil_rs_engine_edit_marks(e.handle(), view(rec)) == VIGIL_RS_REFUSED, "a short record refused");
    std::string op9 = rec;
    op9[0] = 9;
    EXPECT(vigil_rs_engine_edit_marks(e.handle(), view(op9)) == VIGIL_RS_REFUSED, "an unknown op refused");
    EXPECT(vigil_rs_engine_edit_marks(e.handle(), VigilRsStr{nullptr, 8}) == VIGIL_RS_REFUSED, "a null range refused");
    EXPECT(vigil_rs_engine_edit_marks(nullptr, view(rec)) == VIGIL_RS_REFUSED, "a null handle refused");
    std::uint64_t after = 0;
    EXPECT(e.digest(VIGIL_RS_DIGEST_MARKS, 0, after) && after == held, "the refusals changed nothing");
}

// ABI 8: the parity readouts (VigilParity's) and their refusals.
void parityReadouts() {
    const auto frames = golden();
    RustEngine e;
    EngineHost probe;
    probe.initialize();
    EXPECT(e.create() && e.checkSchema(probe.schema()) && e.setConfig(probe.config()) && e.resetSession(frames.front().timeMs), "an engine");
    for (const WorldFrame& f : frames) e.frame(f);
    std::string summary, records, flags;
    EXPECT(e.parity(VIGIL_RS_PARITY_SUMMARY, "golden", summary) && summary.rfind("summary golden records=", 0) == 0 && summary.back() == '\n',
           "the summary line: %s", summary.c_str());
    EXPECT(e.parity(VIGIL_RS_PARITY_RECORDS, "", records) && records.size() > 16, "the records readout (%zu bytes)", records.size());
    const std::string dump = e.dump();
    EXPECT(e.parity(VIGIL_RS_PARITY_ENGINE, "", flags) && !flags.empty() && dump.rfind(flags, 0) == 0, "the engine line is the dump's first");
    VigilRsBuffer buf{};
    EXPECT(vigil_rs_engine_parity(e.handle(), 99, VigilRsStr{nullptr, 0}, &buf) == VIGIL_RS_REFUSED && buf.ptr == nullptr, "an unknown kind refused");
    vigil_rs_buffer_free(buf);
    EXPECT(vigil_rs_engine_parity(e.handle(), VIGIL_RS_PARITY_SUMMARY, VigilRsStr{nullptr, 0}, nullptr) == VIGIL_RS_REFUSED, "a null out refused");
}

void refusalsLeaveTheEngineUsable() {
    VigilRsEngine* r = nullptr;
    vigil_rs_engine_new(&r);
    EXPECT(vigil_rs_engine_set_config(r, view("{ not json")) == VIGIL_RS_REFUSED, "broken configuration refused");
    std::string msg(256, '\0');
    msg.resize(std::min<std::size_t>(vigil_rs_engine_message(r, reinterpret_cast<std::uint8_t*>(msg.data()), msg.size()), msg.size()));
    EXPECT(!msg.empty(), "a refusal says why");
    EXPECT(vigil_rs_engine_set_config(r, view("{\"kind\":\"vigil-engine-config\",\"format\":1,\"values\":{}}")) == VIGIL_RS_REFUSED,
           "a document that leaves parameters out is refused (the host always writes all of them)");
    EXPECT(vigil_rs_engine_check_schema(r, view("{}")) == VIGIL_RS_REFUSED, "another schema refused");
    EXPECT(vigil_rs_engine_frame(r, nullptr) == VIGIL_RS_REFUSED, "null frame refused");
    VigilRsFrame f{};
    f.context = 9;
    EXPECT(vigil_rs_engine_frame(r, &f) == VIGIL_RS_REFUSED, "context out of range refused");
    f.context = 3;
    f.player_count = 3;   // players null
    EXPECT(vigil_rs_engine_frame(r, &f) == VIGIL_RS_REFUSED, "null players with a count refused");
    f.player_count = 0;
    f.context_detail = {nullptr, 5};
    EXPECT(vigil_rs_engine_frame(r, &f) == VIGIL_RS_REFUSED, "null string with a length refused");
    f.context_detail = {nullptr, 0};
    std::uint64_t d = 0;
    EXPECT(vigil_rs_engine_digest(r, 99, 0, &d) == VIGIL_RS_REFUSED, "unknown digest kind refused");
    EXPECT(vigil_rs_engine_digest(r, VIGIL_RS_DIGEST_PULSE, 0, nullptr) == VIGIL_RS_REFUSED, "null out refused");
    EXPECT(vigil_rs_engine_frame(r, &f) == VIGIL_RS_OK, "a valid frame still runs after the refusals");
    EXPECT(vigil_rs_engine_reset_session(nullptr, 0.0) == VIGIL_RS_REFUSED, "null handle refused");
    vigil_rs_engine_free(r);
    vigil_rs_engine_free(nullptr);   // ignored
    vigil_rs_buffer_free(VigilRsBuffer{});
}

void panicIsCaughtAndPoisons() {
    VigilRsEngine* r = nullptr;
    vigil_rs_engine_new(&r);
    EXPECT(vigil_rs_engine_selftest_panic(r) == VIGIL_RS_PANICKED, "the panic is caught and reported");
    std::string msg(512, '\0');
    msg.resize(std::min<std::size_t>(vigil_rs_engine_message(r, reinterpret_cast<std::uint8_t*>(msg.data()), msg.size()), msg.size()));
    EXPECT(msg.find("self-test panic") != std::string::npos, "the message is kept: %s", msg.c_str());
    VigilRsFrame f{};
    EXPECT(vigil_rs_engine_frame(r, &f) == VIGIL_RS_POISONED, "a poisoned engine is never run again");
    std::uint64_t d = 0;
    EXPECT(vigil_rs_engine_digest(r, VIGIL_RS_DIGEST_PULSE, 0, &d) == VIGIL_RS_POISONED, "not even read");
    const std::string rec(64, '\0');
    EXPECT(vigil_rs_engine_edit_marks(r, view(rec)) == VIGIL_RS_POISONED, "nor edited");
    VigilRsBuffer buf{};
    EXPECT(vigil_rs_engine_parity(r, VIGIL_RS_PARITY_SUMMARY, view("x"), &buf) == VIGIL_RS_POISONED && buf.ptr == nullptr, "nor read for parity");
    vigil_rs_buffer_free(buf);
    vigil_rs_engine_free(r);
    // A second engine is unaffected.
    VigilRsEngine* r2 = nullptr;
    EXPECT(vigil_rs_engine_new(&r2) == VIGIL_RS_OK && vigil_rs_engine_reset_session(r2, 0.0) == VIGIL_RS_OK, "a new engine works");
    vigil_rs_engine_free(r2);
}

}  // namespace

int main(int argc, char** argv) {
    static const vigil::test::Test tests[] = {
        {"host runs the Rust engine", hostRunsTheRustEngine},
        {"host keeps the user's files", hostKeepsTheUsersFiles},
        {"one writer per file", oneWriterPerFile},
        {"a failed engine restarts", failedEngineRestarts},
        {"a second failure stops the engine", secondFailureStops},
        {"an engine that cannot start", engineThatCannotStart},
        {"a foreign configuration restarts the engine", foreignConfigurationRestarts},
        {"golden trace with host events", goldenWithHostEvents},
        {"configuration changes reach the Rust engine", configChangesReachRust},
        {"the runtime's queries read the Rust engine", queriesReadTheRustEngine},
        {"queries are cached per call", queriesAreCachedPerCall},
        {"queries on a failed engine", queriesOnAFailedEngine},
        {"the declaration comes from Rust", declarationFromRust},
        {"abi and start checks", abiChecks},
        {"marks edits through the ABI", marksEditsThroughTheAbi},
        {"parity readouts", parityReadouts},
        {"refusals leave the engine usable", refusalsLeaveTheEngineUsable},
        {"panic is caught and poisons", panicIsCaughtAndPoisons},
    };
    return vigil::test::runSuite(argc, argv, tests, "shadow");
}
