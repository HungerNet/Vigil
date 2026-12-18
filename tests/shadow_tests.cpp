// The engine host and the C ABI as Vigil.dll builds them (RUST_PLAN.md P4, P5;
// P5_COMPLETION_PLAN.md V8).
//
// Links vigil_shadow and vigil_rs.lib. The offline runs over the corpus and generated sessions are
// tools/shadow/shadow.cpp; these tests cover the host's own behavior: the start checks, the user's
// files, one writer per file, restart, stop, an engine that cannot start, view repair, ABI refusals
// and panics.

#include "../src/core/json.h"
#include "../src/core/log.h"
#include "../src/detection/trace.h"
#include "../src/shadow/digest.h"
#include "../src/shadow/dump.h"
#include "../src/shadow/host.h"
#include "../src/shadow/view.h"
#include "../src/shadow/view_reference.h"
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

struct HostResult {
    HostStatus status;
    std::string dump, rustDump;
    std::uint64_t generation = 0;
    Tick lastTick = 0;
    int detections = 0;
};

// The golden trace through an engine host, as game/runtime.cpp drives it; `before(host, i)` runs
// before frame i (host events, faults); `setup(host)` before the start.
HostResult runHost(const fs::path& dir, const std::function<void(EngineHost&, std::size_t)>& before = {}, int restarts = 1,
                   const std::function<void(EngineHost&)>& setup = {}) {
    const auto frames = golden();
    log::init((dir / "logs").string());
    EngineHost host;
    host.initialize();
    if (setup) setup(host);
    HostOptions o;
    o.verifyEverySlot = true;
    o.restarts = restarts;
    o.reportDirectory = (dir / "shadow").string();
    host.start(filesIn(dir), o, frames.front().timeMs);
    for (std::size_t i = 0; i < frames.size(); ++i) {
        if (before) before(host, i);
        host.frame(frames[i]);
    }
    HostResult r;
    r.dump = engineDump(host.engine());
    if (host.rust().exists()) r.rustDump = host.rust().dump();
    r.generation = host.engineGeneration();
    r.lastTick = host.engine().lastTick();
    r.detections = host.engine().session().totalDetections();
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

// The user's marks file before Vigil starts.
void writeUsersMarks(const fs::path& dir) {
    Marks m;
    m.setPath((dir / "history" / "marks.json").string());
    m.confirm("00000000-0000-4000-8000-0000000000aa", "Alpha", {"Reach"}, 72.5f);
    m.setExempt("name:Friend", "Friend", true);
    m.addByName("Later", MarkKind::Watch);
}

std::uint64_t fileMarksDigest(const fs::path& dir) {
    Marks m;
    m.setPath((dir / "history" / "marks.json").string());
    return marksDigest(m);
}

void hostRunsTheRustEngine() {
    const fs::path dir = tempDir("vigil-host-run");
    const HostResult r = runHost(dir);
    EXPECT(r.status.state == EngineState::Running && r.status.reason.empty(), "the Rust engine runs: %s", r.status.reason.c_str());
    EXPECT(r.status.frames == 600 && r.lastTick == golden().back().tick, "every frame ran (%llu)", static_cast<unsigned long long>(r.status.frames));
    EXPECT(r.status.viewUpdates >= 600 && r.status.viewChecks == r.status.viewUpdates && r.status.viewRepairs == 0,
           "every view update checked, none repaired (%llu updates)", static_cast<unsigned long long>(r.status.viewUpdates));
    EXPECT(!r.dump.empty() && r.dump == r.rustDump, "the view's full state = the Rust engine's");
    EXPECT(r.detections > 0, "the golden arena's hopper is detected (%d)", r.detections);
    EXPECT(r.status.abi == VIGIL_RS_ABI_VERSION && r.status.rustBuild.find("C ABI " + std::to_string(VIGIL_RS_ABI_VERSION)) != std::string::npos,
           "status carries the build");
}

void hostKeepsTheUsersFiles() {
    const fs::path dir = tempDir("vigil-host-marks");
    writeUsersMarks(dir);
    const std::string before = readAll(dir / "history" / "marks.json");
    EXPECT(!before.empty(), "a marks file to start from");
    std::string afterStart;
    const HostResult r = runHost(dir, [&](EngineHost& host, std::size_t i) {
        if (i == 0) {
            afterStart = readAll(dir / "history" / "marks.json");
            EXPECT(host.engine().marks().confirmed("00000000-0000-4000-8000-0000000000aa") && host.engine().marks().exempt("name:Friend"),
                   "the view shows the marks the Rust engine loaded");
        }
        if (i == 100) host.engine().marks().setWatch("name:Edited", "Edited", true);   // an edit in the UI
    });
    EXPECT(afterStart == before, "starting the Rust engine leaves the marks file as it was");
    const std::string end = readAll(dir / "history" / "marks.json");
    EXPECT(end.find("\"name:Edited\"") != std::string::npos && end.find("\"name:Friend\"") != std::string::npos &&
               end.find("\"user:later\"") != std::string::npos,
           "the edit was saved by the Rust engine, nothing lost");
    EXPECT(r.status.state == EngineState::Running, "%s", r.status.reason.c_str());
    // The same edit through the UI-side store on the same file: the same marks.
    const fs::path cdir = tempDir("vigil-host-marks-cpp");
    fs::create_directories(cdir / "history");
    std::ofstream(cdir / "history" / "marks.json", std::ios::binary) << before;
    {
        Marks m;
        m.setPath((cdir / "history" / "marks.json").string());
        m.setWatch("name:Edited", "Edited", true);
    }
    EXPECT(fileMarksDigest(dir) == fileMarksDigest(cdir), "the marks the C++ store writes for the same edit (wall-clock times aside)");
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
    EXPECT(r.generation == 1, "the UI is told to follow it (generation %llu)", static_cast<unsigned long long>(r.generation));
    EXPECT(r.lastTick == golden().back().tick && r.status.viewRepairs == 0, "it ran every later frame, the view exact");
    EXPECT(r.dump == r.rustDump && r.dump != clean.dump, "with a new session (frames 301-600), shown exactly");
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
    Tick tickAtStop = 0;
    const HostResult r = runHost(dir, [&](EngineHost& host, std::size_t i) {
        panics(host, i);
        if (i == 401) tickAtStop = host.engine().lastTick();
        if (i == 450) host.engine().marks().setWatch("name:AfterStop", "AfterStop", true);   // the UI, after the stop
    });
    EXPECT(r.status.state == EngineState::Stopped && r.status.restarts == 1, "the second failure stopped it: %s", r.status.reason.c_str());
    EXPECT(r.lastTick == tickAtStop && tickAtStop < golden().back().tick, "no frame ran after the stop");
    const std::string end = readAll(dir / "history" / "marks.json");
    EXPECT(end.find("\"name:AfterStop\"") != std::string::npos && end.find("\"name:Friend\"") != std::string::npos,
           "an edit after the stop is saved by the UI-side store, nothing lost");
}

void engineThatCannotStart() {
    const fs::path dir = tempDir("vigil-host-unavailable");
    writeUsersMarks(dir);
    // Every view update broken: the start's first (full) update cannot be shown.
    const HostResult r = runHost(dir, [](EngineHost& host, std::size_t i) {
        if (i == 10) host.engine().marks().setWatch("name:Edited", "Edited", true);
    }, 1, [](EngineHost& host) { host.tamperView = [](std::string& u) { if (u.size() > 40) u[30] ^= 0x01; }; });
    EXPECT(r.status.state == EngineState::Unavailable && r.status.reason.find("could not start") != std::string::npos,
           "unavailable: %s", r.status.reason.c_str());
    EXPECT(r.status.frames == 0 && r.detections == 0, "no detection in this game start");
    const std::string end = readAll(dir / "history" / "marks.json");
    EXPECT(end.find("\"name:Edited\"") != std::string::npos && end.find("\"user:later\"") != std::string::npos,
           "the Records work: the user's marks loaded and an edit saved");
}

void brokenViewIsRepaired() {
    const fs::path dir = tempDir("vigil-host-repair");
    int left = 0;
    const HostResult r = runHost(dir / "once", [&](EngineHost& host, std::size_t i) {
        if (i == 200) {
            left = 1;
            host.tamperView = [&left](std::string& u) {
                if (left > 0 && u.size() > 100) { --left; u[u.size() - 10] ^= 0x10; }
            };
        }
    });
    EXPECT(r.status.state == EngineState::Running, "the Rust engine still runs: %s", r.status.reason.c_str());
    EXPECT(r.status.viewRepairs == 1 && !r.status.lastRepair.empty(), "the bad update was found and repaired: %s", r.status.lastRepair.c_str());
    EXPECT(r.dump == r.rustDump, "and the view is exact");
    // Every update broken from then on: a fresh engine cannot be shown either, so the engine stops.
    const HostResult b = runHost(dir / "always", [&](EngineHost& host, std::size_t i) {
        if (i == 200) host.tamperView = [](std::string& u) { if (u.size() > 40) u[30] ^= 0x01; };
    });
    EXPECT(b.status.state == EngineState::Stopped && b.status.restarts == 1 && b.status.reason.find("view") != std::string::npos,
           "an unrepairable view restarts, then stops: %s", b.status.reason.c_str());
}

void goldenWithHostEvents() {
    const fs::path dir = tempDir("vigil-host-events");
    const auto frames = golden();
    const HostResult r = runHost(dir, [&](EngineHost& host, std::size_t i) {
        // A world change the runtime reports directly and in the next frame, and a session reset.
        if (i == 200) host.worldChanged();
        if (i == 450) host.resetSession(frames[i].timeMs);
    });
    EXPECT(r.status.state == EngineState::Running && r.status.viewRepairs == 0, "%s", r.status.reason.c_str());
    EXPECT(r.dump == r.rustDump, "the view = the Rust engine after a world change and a reset");
    EXPECT(r.status.viewUpdates >= 602, "every call updated the view (%llu)", static_cast<unsigned long long>(r.status.viewUpdates));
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
            host.setConfig(c);   // what the runtime's settings sync does at the top of a pump (P7D: the host owns it)
        }
        if (i == 101) {
            std::uint64_t theirs = 0;
            host.rust().digest(kDigestConfig, 0, theirs);
            EXPECT(theirs == configDigest(host.config()) && theirs == configDigest(host.engine().config()),
                   "the Rust engine runs the host's configuration (and the view shows it)");
        }
    });
    EXPECT(r.status.state == EngineState::Running && r.status.viewRepairs == 0, "configuration changes mid-session: %s", r.status.reason.c_str());
}

// ── P7D: the runtime's queries (P7D_PLAN.md V1, V3, V5, V6) ──────────────────────────────────

// Every call's answers equal the view's (the host's checked reference); the runtime's reads, explicitly
// compared here too, are the Rust engine's.
void queriesEqualTheView() {
    const fs::path dir = tempDir("vigil-host-queries");
    writeUsersMarks(dir);
    std::size_t compared = 0, withAlerts = 0;
    std::string firstBad;
    const HostResult r = runHost(dir, [&](EngineHost& host, std::size_t i) {
        if (i == 0) return;
        const RuntimeState& s = host.queryState();
        const std::vector<RuntimePlayer>& p = host.queryPlayers();
        const std::vector<RuntimeAlert> a = host.queryAlerts(0);
        std::string d = firstDifference(s, viewState(host.engine()));
        if (d.empty()) d = firstDifference(p, viewPlayers(host.engine()));
        if (d.empty()) d = firstDifference(a, viewAlerts(host.engine(), 0));
        if (!d.empty() && firstBad.empty()) firstBad = "frame " + std::to_string(i) + ": " + d;
        ++compared;
        if (!a.empty()) ++withAlerts;
        if (i == 300) host.engine().marks().setWatch("name:Edited", "Edited", true);   // an edit in the UI
    });
    EXPECT(firstBad.empty(), "the runtime's reads equal the view's (%s)", firstBad.c_str());
    EXPECT(compared == 599 && withAlerts > 0, "read after every frame (%zu), alerts among them (%zu)", compared, withAlerts);
    EXPECT(r.status.queryChecks >= 601 && r.status.queryDifferences == 0 && r.status.declaration == "rust",
           "the host checked every call (%llu checks, %u differences, declaration %s)", static_cast<unsigned long long>(r.status.queryChecks),
           r.status.queryDifferences, r.status.declaration.c_str());
    const std::string log = readAll(dir / "logs" / "runtime.log");
    EXPECT(log.find("runtime queries: " + std::to_string(r.status.queryChecks) + " checks, no differences") != std::string::npos,
           "the game-close line reports them");
}

// A difference between the Rust answers and the view's is reported once (log and file) and stops the
// comparison; the runtime keeps reading the Rust engine.
void queryDifferenceIsReported() {
    const fs::path dir = tempDir("vigil-host-query-difference");
    float rustSuspicion = -1.f, readSuspicion = -2.f;
    const HostResult r = runHost(dir, [&](EngineHost& host, std::size_t i) {
        if (i == 250) {
            host.tamperReference = [](std::vector<RuntimePlayer>& p) {
                for (RuntimePlayer& x : p) if (!x.local) { x.suspicion += 1.f; break; }
            };
        }
        if (i == 400) {
            for (const RuntimePlayer& x : viewPlayers(host.engine())) if (!x.local) { rustSuspicion = x.suspicion; break; }
            for (const RuntimePlayer& x : host.queryPlayers()) if (!x.local) { readSuspicion = x.suspicion; break; }
        }
    });
    EXPECT(r.status.queryDifferences == 1 && r.status.firstQueryDifference.find("suspicion") != std::string::npos,
           "one difference, named (%u: %s)", r.status.queryDifferences, r.status.firstQueryDifference.c_str());
    EXPECT(r.status.queryChecks == 251 && r.status.state == EngineState::Running, "the comparison stopped there, the engine runs (%llu checks)",
           static_cast<unsigned long long>(r.status.queryChecks));
    EXPECT(rustSuspicion == readSuspicion, "the runtime still reads the Rust engine's answers");
    std::size_t reports = 0;
    std::string report;
    if (fs::exists(dir / "shadow")) {
        for (const auto& e : fs::directory_iterator(dir / "shadow")) { ++reports; report = readAll(e.path()); }
    }
    EXPECT(reports == 1 && report.find("first difference: player") != std::string::npos && report.find("--- the view ---") != std::string::npos,
           "one report with both answers");
    const std::string log = readAll(dir / "logs" / "runtime.log");
    EXPECT(countOf(log, "the runtime's queries differ from the view") == 1 && log.find("1 difference") != std::string::npos, "logged once, and at close");
}

// The fallback (diagnostics.viewQueries) answers from the view; without it, a stopped engine answers none
// (P7D_PLAN.md §6, D1), and a query on a poisoned engine answers none until the next call restarts it.
void queryFallbackAndFailures() {
    const fs::path dir = tempDir("vigil-host-query-fallback");
    std::size_t viewPlayersAfterStop = 0, rustPlayersAfterStop = 7, fallbackPlayersAfterStop = 0;
    int armed = 0;
    const auto panics = panicAt({200, 400}, armed);
    const HostResult r = runHost(dir, [&](EngineHost& host, std::size_t i) {
        panics(host, i);
        if (i == 150) {
            host.setViewQueries(true);
            const std::string d = firstDifference(host.queryPlayers(), viewPlayers(host.engine()));
            EXPECT(d.empty() && !host.queryPlayers().empty() && host.status().viewQueries, "the fallback answers the view's players");
            host.setViewQueries(false);
        }
        if (i == 450) {
            viewPlayersAfterStop = host.engine().session().players().size();
            rustPlayersAfterStop = host.queryPlayers().size();
            host.setViewQueries(true);
            fallbackPlayersAfterStop = host.queryPlayers().size();
            host.setViewQueries(false);
        }
    });
    EXPECT(r.status.state == EngineState::Stopped, "stopped: %s", r.status.reason.c_str());
    EXPECT(rustPlayersAfterStop == 0 && viewPlayersAfterStop > 0 && fallbackPlayersAfterStop == viewPlayersAfterStop,
           "stopped: no players from the queries (%zu), the fallback reads the view's last state (%zu of %zu)", rustPlayersAfterStop,
           fallbackPlayersAfterStop, viewPlayersAfterStop);
    // A query on a poisoned engine: nothing; the next call restarts it.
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
    EXPECT(poisonedPlayers == 0 && p.status.state == EngineState::Restarted && p.generation == 1 && p.status.queryDifferences == 0,
           "a poisoned engine answers none, then a fresh engine takes over (%s)", p.status.reason.c_str());
    EXPECT(seqAfter == 0, "its alerts start over");
}

// The declaration from Rust equals the C++ model's: the document byte for byte, every warning predicate on
// a value grid (P7D_PLAN.md V3); and the parser refuses what it must and reads back exactly.
void declarationFromRust() {
    EngineHost host;
    host.initialize();
    const ConfigSchema& rust = host.schema();
    const ConfigSchema& model = host.engine().schema();
    EXPECT(host.status().declaration == "rust" && &rust != &model, "the host declares the Rust engine's parameters");
    EXPECT(schemaToJson(rust, 2) == schemaToJson(model, 2) && rust.compatible(model), "the same document (%zu parameters)", rust.size());
    std::size_t predicates = 0, points = 0;
    std::string bad;
    for (std::size_t k = 0; k < model.size(); ++k) {
        const ParamSpec& a = rust.params()[k];
        const ParamSpec& b = model.params()[k];
        if (static_cast<bool>(a.warnWhen) != static_cast<bool>(b.warnWhen)) { bad = b.key + " (presence)"; break; }
        if (!b.warnWhen) continue;
        ++predicates;
        for (int i = -400; i <= 400 && bad.empty(); ++i) {
            const double v = i * 0.25;
            ++points;
            if (a.warnWhen(ParamView{v}) != b.warnWhen(ParamView{v})) bad = b.key + " at " + std::to_string(v);
        }
        const double odd[] = {-0.0, 1e9, -1e9, std::numeric_limits<double>::infinity(), std::numeric_limits<double>::quiet_NaN()};
        for (double v : odd) {
            if (bad.empty() && a.warnWhen(ParamView{v}) != b.warnWhen(ParamView{v})) bad = b.key + " at an extreme value";
        }
    }
    EXPECT(bad.empty() && predicates > 0, "every warning predicate answers as the C++ model's (%zu predicates, %zu points%s%s)", predicates, points,
           bad.empty() ? "" : "; differs: ", bad.c_str());
    // The parser.
    const std::string doc = schemaToJson(model, 2);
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
    EXPECT(vigil_rs_abi_version() == VIGIL_RS_ABI_VERSION, "ABI %u", vigil_rs_abi_version());
    EXPECT(vigil_rs_panic_unwinds() == 1, "built with panic = unwind");
    const VigilRsStr info = vigil_rs_build_info();
    const std::string s(reinterpret_cast<const char*>(info.ptr), info.len);
    EXPECT(s.find("(Vigil Rust engine, C ABI " + std::to_string(VIGIL_RS_ABI_VERSION) + ")") != std::string::npos, "build info: %s", s.c_str());
    // create() compares the layout digest with this side's sizeof/offsetof.
    RustEngine r;
    EXPECT(r.create() && r.exists(), "starts: %s", r.failure().c_str());
    EXPECT(r.abi() == VIGIL_RS_ABI_VERSION && r.buildInfo() == s, "the wrapper carries the build");
}

void userMarksRoundTrip() {
    const fs::path dir = tempDir("vigil-host-marks-bytes");
    Marks m;
    m.setPath((dir / "marks.json").string());
    m.setWatch("00000000-0000-4000-8000-000000000001", "Alpha", true);
    m.confirm("00000000-0000-4000-8000-000000000002", "Bravo", {"Reach", "KillAura"}, 81.25f);
    m.setExempt("name:Charlie", "Charlie", true);
    m.setNote("00000000-0000-4000-8000-000000000002", std::string(600, 'n'));
    m.addByName("Delta", MarkKind::Watch);
    m.addByName("Echo", MarkKind::Exempt);
    m.confirm("00000000-0000-4000-8000-000000000003", "Foxtrot", {}, -1.f);
    m.unconfirm("00000000-0000-4000-8000-000000000003");
    // The bytes the host sends after a UI edit: the Rust engine holds the same marks.
    const std::string bytes = EngineAccess::encodeMarks(m);
    VigilRsEngine* r = nullptr;
    EXPECT(vigil_rs_engine_new(&r) == VIGIL_RS_OK && r, "engine");
    EXPECT(vigil_rs_engine_set_user_marks(r, view(bytes)) == VIGIL_RS_OK, "marks accepted");
    std::uint64_t theirs = 0;
    EXPECT(vigil_rs_engine_digest(r, VIGIL_RS_DIGEST_MARKS, 0, &theirs) == VIGIL_RS_OK && theirs == marksDigest(m), "Rust marks = C++ marks");
    EXPECT(vigil_rs_engine_set_user_marks(r, view(bytes.substr(0, bytes.size() - 1))) == VIGIL_RS_REFUSED, "truncated marks refused");
    vigil_rs_engine_free(r);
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
        {"a broken view is repaired", brokenViewIsRepaired},
        {"golden trace with host events", goldenWithHostEvents},
        {"configuration changes reach the Rust engine", configChangesReachRust},
        {"the runtime's queries equal the view", queriesEqualTheView},
        {"a query difference is reported", queryDifferenceIsReported},
        {"query fallback and failures", queryFallbackAndFailures},
        {"the declaration comes from Rust", declarationFromRust},
        {"abi and start checks", abiChecks},
        {"user marks round trip", userMarksRoundTrip},
        {"refusals leave the engine usable", refusalsLeaveTheEngineUsable},
        {"panic is caught and poisons", panicIsCaughtAndPoisons},
    };
    return vigil::test::runSuite(argc, argv, tests, "shadow");
}
