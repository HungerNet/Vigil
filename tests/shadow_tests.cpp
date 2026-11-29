// Shadow mode — the host and the C ABI as Vigil.dll builds them (RUST_PLAN.md P4, P4_PLAN.md V5).
//
// Links vigil_shadow and vigil_rs.lib (only built with VIGIL_RUST_ENGINE=ON). The offline
// differential runs (corpus, generated sessions, sensitivity) are tools/shadow/shadow.cpp; these
// tests cover the host's own behavior: start checks, the marks document, refusals, panics and
// poisoning, the difference report, the kill switch and the cost budget.

#include "../src/core/json.h"
#include "../src/detection/trace.h"
#include "../src/shadow/digest.h"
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
    EXPECT(s.find("(Vigil Rust engine, C ABI 1)") != std::string::npos, "build info: %s", s.c_str());
    // start() compares the layout digest with this side's sizeof/offsetof.
    Shadow sh;
    Engine e;
    e.initialize();
    EXPECT(sh.start(e, nullptr) && sh.comparing(), "starts: %s", sh.status().reason.c_str());
    EXPECT(sh.status().abi == 1 && sh.status().buildInfo == s, "status carries the build");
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

}  // namespace

int main(int argc, char** argv) {
    static const vigil::test::Test tests[] = {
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
