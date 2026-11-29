// Shadow mode — the host and the C ABI as Vigil.dll builds them (RUST_PLAN.md P4, P4_PLAN.md V5).
//
// Links vigil_shadow and vigil_rs.lib (only built with VIGIL_RUST_ENGINE=ON). The offline
// differential runs (corpus, generated sessions, sensitivity) are tools/shadow/shadow.cpp; these
// tests cover the host's own behavior: start checks, the marks document, refusals, panics and
// poisoning, the difference report, the kill switch and the cost budget.

#include "../src/core/json.h"
#include "../src/core/log.h"
#include "../src/detection/trace.h"
#include "../src/shadow/digest.h"
#include "../src/shadow/dump.h"
#include "../src/shadow/host.h"
#include "../src/shadow/shadow.h"
#include "../src/shadow/vigil_rs.h"
#include "test_framework.h"

#include <filesystem>
#include <fstream>
#include <functional>
#include <set>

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

VigilRsStr view(const std::string& s) { return {reinterpret_cast<const std::uint8_t*>(s.data()), s.size()}; }

// Runs frames through a C++ engine and a shadow; `tweak(i, frame)` may change what the Rust
// engine receives for frame i.
ShadowStatus run(Shadow& sh, const std::vector<WorldFrame>& frames, const std::function<void(std::size_t, Engine&, WorldFrame&)>& between = {},
                 const std::function<void(std::size_t, WorldFrame&)>& tweak = {}) {
    Engine e;
    e.initialize();
    sh.start(e, nullptr);
    e.resetSession(frames.front().timeMs);
    sh.resetSession(e, frames.front().timeMs);
    for (std::size_t i = 0; i < frames.size(); ++i) {
        WorldFrame f = frames[i];
        if (between) between(i, e, f);
        sh.beforeFrame(e);
        e.onFrame(f);
        WorldFrame r = f;
        if (tweak) tweak(i, r);
        sh.afterFrame(e, r);
    }
    return sh.status();
}

void abiChecks() {
    EXPECT(Shadow::built(), "this test binary links vigil_rs.lib");
    EXPECT(vigil_rs_abi_version() == VIGIL_RS_ABI_VERSION, "ABI %u", vigil_rs_abi_version());
    EXPECT(vigil_rs_panic_unwinds() == 1, "built with panic = unwind");
    const VigilRsStr info = vigil_rs_build_info();
    const std::string s(reinterpret_cast<const char*>(info.ptr), info.len);
    EXPECT(s.find("(Vigil Rust engine, C ABI 2)") != std::string::npos, "build info: %s", s.c_str());
    // start() compares the layout digest with this side's sizeof/offsetof.
    Shadow sh;
    Engine e;
    e.initialize();
    EXPECT(sh.start(e, nullptr) && sh.comparing(), "starts: %s", sh.status().reason.c_str());
    EXPECT(sh.status().abi == 2 && sh.status().buildInfo == s, "status carries the build");
}

void goldenAgrees() {
    const auto frames = golden();
    EXPECT(frames.size() == 600, "golden trace frames %zu", frames.size());
    Shadow sh;
    const ShadowStatus st = run(sh, frames, [](std::size_t i, Engine& e, WorldFrame& f) {
        // A world change the runtime reports directly and in the next frame, and a session reset.
        if (i == 200) { e.onWorldChanged(); f.worldChanged = true; }
        if (i == 450) e.resetSession(f.timeMs);
    });
    // (the world change and reset above went to C++ only: this run is expected to differ)
    EXPECT(st.state == ShadowState::Different, "C++-only world change is seen: %s", st.reason.c_str());
    EXPECT(st.differenceFrame == 201, "seen on the frame it happened (frame %llu)", static_cast<unsigned long long>(st.differenceFrame));

    // The same events through the host, as game/runtime.cpp does it: no difference.
    Shadow ok;
    Engine e;
    e.initialize();
    ok.start(e, nullptr);
    e.resetSession(frames.front().timeMs);
    ok.resetSession(e, frames.front().timeMs);
    for (std::size_t i = 0; i < frames.size(); ++i) {
        WorldFrame f = frames[i];
        if (i == 200) { e.onWorldChanged(); ok.worldChanged(e); f.worldChanged = true; }
        if (i == 450) { e.resetSession(f.timeMs); ok.resetSession(e, f.timeMs); }
        ok.beforeFrame(e);
        e.onFrame(f);
        ok.afterFrame(e, f);
    }
    EXPECT(ok.comparing(), "golden trace with a world change and a reset: %s", ok.status().reason.c_str());
    EXPECT(ok.status().frames == 600, "every frame compared (%llu)", static_cast<unsigned long long>(ok.status().frames));
    EXPECT(ok.status().slotsCompared >= 600, "sweep slots compared (%llu)", static_cast<unsigned long long>(ok.status().slotsCompared));
}

void marksDocumentRoundTrips() {
    const fs::path dir = tempDir("vigil-shadow-marks");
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
    const std::string doc = Shadow::marksDocument(m);
    // The document is what Marks::save wrote for the same marks.
    EXPECT(doc == readAll(dir / "marks.json"), "marks document = the bytes Marks::save writes");
    // C++ reads it back to the same marks.
    Marks back;
    std::ofstream(dir / "copy.json", std::ios::binary) << doc;
    back.setPath((dir / "copy.json").string());
    EXPECT(marksDigest(back) == marksDigest(m), "C++ round trip");
    // And so does the Rust engine.
    VigilRsEngine* r = nullptr;
    EXPECT(vigil_rs_engine_new(&r) == VIGIL_RS_OK && r, "engine");
    EXPECT(vigil_rs_engine_set_marks(r, view(doc)) == VIGIL_RS_OK, "marks accepted");
    std::uint64_t theirs = 0;
    EXPECT(vigil_rs_engine_digest(r, VIGIL_RS_DIGEST_MARKS, 0, &theirs) == VIGIL_RS_OK && theirs == marksDigest(m), "Rust marks = C++ marks");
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

void differenceIsReported() {
    const fs::path dir = tempDir("vigil-shadow-report");
    const auto frames = golden();
    Shadow sh;
    ShadowOptions o;
    o.reportDirectory = dir.string();
    o.version = "test";
    sh.configure(o);
    // The Rust engine sees frame 300 one millisecond later. (A difference that never reaches the
    // engine's outputs — say one player 0.25 blocks off for a single frame — is not a behavioral
    // difference and is not reported; tools/shadow --sensitivity uses persistent ones.)
    const ShadowStatus st = run(sh, frames, {}, [](std::size_t i, WorldFrame& f) {
        if (i == 300) f.timeMs += 1.0;
    });
    EXPECT(st.state == ShadowState::Different, "the difference is found: %s", st.reason.c_str());
    EXPECT(st.differenceFrame == 301, "on the frame it happened (frame %llu)", static_cast<unsigned long long>(st.differenceFrame));
    EXPECT(st.differences == 1 && st.frames == st.differenceFrame - 1, "comparison stops at the first difference");
    EXPECT(!st.reportPath.empty() && fs::exists(st.reportPath), "a report is written");
    const std::string text = readAll(st.reportPath);
    for (const char* section : {"== first differing line", "== configuration", "== marks (C++)", "== last frames", "== C++ full state",
                                "== Rust full state", "Contains player names"}) {
        EXPECT(text.find(section) != std::string::npos, "report has \"%s\"", section);
    }
    // Only the report directory was written.
    std::set<std::string> files;
    for (const auto& entry : fs::directory_iterator(dir)) files.insert(entry.path().filename().string());
    EXPECT(files.size() == 1, "one file in the report directory (%zu)", files.size());
}

void killSwitchAndBudget() {
    const auto frames = golden();
    Shadow off;
    off.disable("switched off");
    Engine e;
    e.initialize();
    off.beforeFrame(e);
    e.onFrame(frames[0]);
    off.afterFrame(e, frames[0]);
    EXPECT(off.status().state == ShadowState::Off && off.status().frames == 0 && off.status().reason == "switched off", "off stays off");

    Shadow tight;
    ShadowOptions o;
    o.budgetMicros = 0.001;   // every frame costs more than a nanosecond
    o.budgetWindow = 5;
    tight.configure(o);
    const ShadowStatus st = run(tight, frames);
    EXPECT(st.state == ShadowState::Stopped && st.reason.find("cost budget") != std::string::npos, "the budget stops it: %s", st.reason.c_str());
    EXPECT(st.frames == 5, "after the window (%llu frames)", static_cast<unsigned long long>(st.frames));
}

void writesNoFile() {
    // The Rust engine has no path of its own: a whole session writes nothing anywhere.
    const fs::path dir = tempDir("vigil-shadow-nofiles");
    const fs::path before = fs::current_path();
    fs::current_path(dir);
    {
        Shadow sh;   // no report directory
        run(sh, golden());
        EXPECT(sh.comparing(), "%s", sh.status().reason.c_str());
    }
    std::size_t n = 0;
    for (const auto& entry : fs::recursive_directory_iterator(dir)) { (void)entry; ++n; }
    fs::current_path(before);
    EXPECT(n == 0, "no file written (%zu)", n);
}

void configChangesReachRust() {
    const auto frames = golden();
    Shadow sh;
    const ShadowStatus st = run(sh, frames, [](std::size_t i, Engine& e, WorldFrame&) {
        if (i == 100 || i == 400) {
            EngineConfig c = e.config();
            const ParamId mon = e.schema().find("general.monitoring");
            c.set(mon, c.b(mon) ? 0.0 : 1.0);
            const ParamId w = e.schema().find("checks.bhop.weight");
            if (w != kNoParam) c.set(w, c.value(w) * 1.5);
            e.setConfig(c);   // what SettingsSync does at the top of a pump
        }
    });
    EXPECT(st.state == ShadowState::Running && st.frames == 600, "configuration changes mid-session: %s", st.reason.c_str());
}

// ── P5: the engine host (P5_PLAN.md V8) ─────────────────────────────────────────────────────

struct HostResult {
    HostStatus status;
    std::uint64_t pulse = 0;
    std::string dump;
    std::uint64_t generation = 0;
};

HostFiles filesIn(const fs::path& dir) {
    HostFiles f;
    f.historyPath = (dir / "history" / "players.json").string();
    f.marksPath = (dir / "history" / "marks.json").string();
    f.journalDirectory = (dir / "sessions").string();
    return f;
}

// The golden trace through an engine host, as game/runtime.cpp drives it; `before(host, i)` runs
// before frame i (host events, faults).
HostResult runHost(const fs::path& dir, bool rust, bool companion, const std::function<void(EngineHost&, std::size_t)>& before = {}) {
    const auto frames = golden();
    log::init((dir / "logs").string());
    EngineHost host;
    host.initialize();
    HostOptions o;
    o.cppEngine = !rust;
    o.companion = companion;
    o.reportDirectory = (dir / "reports").string();
    o.version = "test";
    o.budgetWindow = 0;
    o.verifyEverySlot = true;
    host.start(filesIn(dir), o, [](Engine&) {}, frames.front().timeMs);
    for (std::size_t i = 0; i < frames.size(); ++i) {
        if (before) before(host, i);
        host.frame(frames[i]);
    }
    HostResult r;
    r.pulse = pulseDigest(host.engine());
    r.dump = engineDump(host.engine());
    r.generation = host.engineGeneration();
    host.shutdown();
    r.status = host.status();
    log::init("");
    return r;
}

std::size_t countOf(const std::string& text, const std::string& what) {
    std::size_t n = 0;
    for (std::size_t at = text.find(what); at != std::string::npos; at = text.find(what, at + 1)) ++n;
    return n;
}

void hostChoosesTheEngine() {
    const fs::path dir = tempDir("vigil-host-mode");
    const HostResult rust = runHost(dir / "rust", true, true);
    EXPECT(rust.status.mode == EngineMode::Rust && rust.status.reason.empty(), "the Rust engine drives by default: %s", rust.status.reason.c_str());
    EXPECT(rust.status.viewUpdates >= 600 && rust.status.viewChecks == rust.status.viewUpdates && rust.status.viewRepairs == 0,
           "every view update checked, none repaired (%llu updates)", static_cast<unsigned long long>(rust.status.viewUpdates));
    EXPECT(rust.status.parity.state == ShadowState::Stopped && rust.status.parity.reason == "the game is closing" &&
               rust.status.parity.frames == 600,
           "the C++ standby agreed on every frame: %s", rust.status.parity.reason.c_str());
    const HostResult cpp = runHost(dir / "cpp", false, true);
    EXPECT(cpp.status.mode == EngineMode::Cpp && cpp.status.reason.find("diagnostics.cppEngine") != std::string::npos,
           "the fallback switch: %s", cpp.status.reason.c_str());
    EXPECT(cpp.status.parity.frames == 600 && cpp.status.parity.differences == 0, "the Rust shadow agreed on every frame (P4)");
    EXPECT(rust.pulse == cpp.pulse && rust.dump == cpp.dump, "the same session either way, in the full state");
    const HostResult alone = runHost(dir / "alone", true, false);
    EXPECT(alone.status.mode == EngineMode::Rust && alone.status.parity.state == ShadowState::Off, "no standby when switched off");
    EXPECT(alone.dump == rust.dump, "and the same session");
}

void hostKeepsTheUsersFiles() {
    // The user's marks file before Vigil starts.
    const fs::path dir = tempDir("vigil-host-marks");
    {
        Marks m;
        m.setPath((dir / "history" / "marks.json").string());
        m.confirm("00000000-0000-4000-8000-0000000000aa", "Alpha", {"Reach"}, 72.5f);
        m.setExempt("name:Friend", "Friend", true);
        m.addByName("Later", MarkKind::Watch);
    }
    const std::string before = readAll(dir / "history" / "marks.json");
    EXPECT(!before.empty(), "a marks file to start from");
    std::string afterStart;
    const HostResult r = runHost(dir, true, true, [&](EngineHost& host, std::size_t i) {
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
    EXPECT(r.status.mode == EngineMode::Rust && r.status.parity.differences == 0, "the standby got the edit too: %s", r.status.parity.reason.c_str());
    // The file the C++ engine would have written for the same session and the same edit.
    const fs::path cdir = tempDir("vigil-host-marks-cpp");
    fs::create_directories(cdir / "history");
    std::ofstream(cdir / "history" / "marks.json", std::ios::binary) << before;
    runHost(cdir, false, false, [&](EngineHost& host, std::size_t i) {
        if (i == 100) host.engine().marks().setWatch("name:Edited", "Edited", true);
    });
    Marks a, b;
    a.setPath((dir / "history" / "marks.json").string());
    b.setPath((cdir / "history" / "marks.json").string());
    EXPECT(marksDigest(a) == marksDigest(b), "the same marks as the C++ engine writes (wall-clock times aside)");
}

void oneWriterPerFile() {
    const fs::path rdir = tempDir("vigil-host-writer-rust"), cdir = tempDir("vigil-host-writer-cpp");
    runHost(rdir, true, true);
    runHost(cdir, false, false);
    const std::string rl = readAll(rdir / "logs" / "detections.log"), cl = readAll(cdir / "logs" / "detections.log");
    EXPECT(countOf(cl, "DETECTION ") > 0, "the golden arena's hopper is detected (%zu lines)", countOf(cl, "DETECTION "));
    EXPECT(countOf(rl, "DETECTION ") == countOf(cl, "DETECTION "), "each detection logged once with the standby beside Rust (%zu vs %zu)",
           countOf(rl, "DETECTION "), countOf(cl, "DETECTION "));
    std::size_t rj = 0, cj = 0;
    std::string rjText, cjText;
    for (const auto& e : fs::directory_iterator(rdir / "sessions")) { ++rj; rjText = readAll(e.path()); }
    for (const auto& e : fs::directory_iterator(cdir / "sessions")) { ++cj; cjText = readAll(e.path()); }
    EXPECT(rj == 1 && cj == 1, "one journal file (%zu, %zu)", rj, cj);
    EXPECT(countOf(rjText, "\"type\":\"evidence\"") == countOf(cjText, "\"type\":\"evidence\"") && countOf(rjText, "\n") == countOf(cjText, "\n"),
           "the same journal lines");
    EXPECT(fs::exists(rdir / "history" / "players.json"), "the history was written by the Rust engine");
}

void failoverKeepsTheSession() {
    const fs::path dir = tempDir("vigil-host-failover");
    bool armed = false;
    const HostResult r = runHost(dir / "rust", true, true, [&](EngineHost& host, std::size_t i) {
        if (i == 300) {
            armed = true;
            host.afterRustCall = [&armed](RustEngine& rust) {
                if (armed) { armed = false; rust.selftestPanic(); }
            };
        }
    });
    const HostResult cpp = runHost(dir / "cpp", false, false);
    EXPECT(r.status.failedOver && r.status.mode == EngineMode::Cpp && r.status.reason.find("panicked") != std::string::npos,
           "the C++ engine took over: %s", r.status.reason.c_str());
    EXPECT(r.generation == 1, "the UI is told to follow it (generation %llu)", static_cast<unsigned long long>(r.generation));
    EXPECT(r.dump == cpp.dump, "the session continued exactly as the C++ engine alone runs it");
    EXPECT(countOf(readAll(dir / "rust" / "logs" / "detections.log"), "DETECTION ") == countOf(readAll(dir / "cpp" / "logs" / "detections.log"), "DETECTION "),
           "no log line lost or doubled across the failover");
    // Without a standby: a new C++ engine and a new session.
    armed = false;
    const HostResult fresh = runHost(dir / "fresh", true, false, [&](EngineHost& host, std::size_t i) {
        if (i == 300) {
            armed = true;
            host.afterRustCall = [&armed](RustEngine& rust) {
                if (armed) { armed = false; rust.selftestPanic(); }
            };
        }
    });
    EXPECT(fresh.status.failedOver && fresh.status.mode == EngineMode::Cpp, "a new C++ engine took over");
    EXPECT(fresh.dump != cpp.dump && !fresh.dump.empty(), "with a new session (it saw frames 301-600 only)");
}

void brokenViewIsRepaired() {
    const fs::path dir = tempDir("vigil-host-repair");
    int left = 0;
    const HostResult r = runHost(dir, true, true, [&](EngineHost& host, std::size_t i) {
        if (i == 200) {
            left = 1;
            host.tamperView = [&left](std::string& u) {
                if (left > 0 && u.size() > 100) { --left; u[u.size() - 10] ^= 0x10; }
            };
        }
    });
    EXPECT(r.status.mode == EngineMode::Rust && !r.status.failedOver, "the Rust engine still drives");
    EXPECT(r.status.viewRepairs == 1 && !r.status.lastRepair.empty(), "the bad update was found and repaired: %s", r.status.lastRepair.c_str());
    EXPECT(r.status.parity.differences == 0, "the engines never disagreed");
    // Every update broken from then on: the Rust engine cannot be shown, so the C++ engine drives.
    const HostResult b = runHost(dir / "always", true, true, [&](EngineHost& host, std::size_t i) {
        if (i == 200) host.tamperView = [](std::string& u) { if (u.size() > 40) u[30] ^= 0x01; };
    });
    EXPECT(b.status.failedOver && b.status.reason.find("view") != std::string::npos, "an unrepairable view hands over: %s", b.status.reason.c_str());
}

}  // namespace

int main(int argc, char** argv) {
    static const vigil::test::Test tests[] = {
        {"host chooses the engine", hostChoosesTheEngine},
        {"host keeps the user's files", hostKeepsTheUsersFiles},
        {"one writer per file", oneWriterPerFile},
        {"failover keeps the session", failoverKeepsTheSession},
        {"a broken view is repaired", brokenViewIsRepaired},
        {"abi and start checks", abiChecks},
        {"golden trace with host events", goldenAgrees},
        {"marks document round trip", marksDocumentRoundTrips},
        {"refusals leave the engine usable", refusalsLeaveTheEngineUsable},
        {"panic is caught and poisons", panicIsCaughtAndPoisons},
        {"difference is reported", differenceIsReported},
        {"kill switch and cost budget", killSwitchAndBudget},
        {"shadow writes no file", writesNoFile},
        {"configuration changes reach the Rust engine", configChangesReachRust},
    };
    return vigil::test::runSuite(argc, argv, tests, "shadow");
}
