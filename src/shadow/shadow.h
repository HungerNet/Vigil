#pragma once
// Vigil shadow mode — the Rust engine beside the C++ engine (RUST_PLAN.md §6.3, P4_PLAN.md §3).
//
// Since RUST_PLAN P5 the Rust engine drives Vigil (host.h); this is Vigil's C++ fallback mode
// (`diagnostics.cppEngine`), exactly as P4 built it: the C++ engine drives the product, and a Shadow
// owns one Rust engine (rust_engine.h, the C ABI in vigil_rs.h) and hands it exactly what the C++
// engine receives — the same frames, configuration snapshots, marks and history, at the same points
// — then compares the two after every frame with binary digests (digest.h). Nothing the Rust engine
// concludes reaches the user: the Shadow only ever holds a const reference to the C++ engine, and
// the Rust engine has no path and no sink, so it writes none of the user's files.
//
// Host call sequence (EngineHost in C++ mode; tools/shadow/shadow.cpp does the same offline):
//
//   engine.setHistoryPath / setMarksPath / setJournalDirectory
//   shadow.start(engine, historyBytes)                 checks, schema, configuration, marks, history
//   engine.resetSession(t);  shadow.resetSession(engine, t)
//   per pump:  engine.onWorldChanged();  shadow.worldChanged(engine)          (when the world changed)
//              shadow.beforeFrame(engine)              configuration / marks changed since the last frame
//              engine.onFrame(frame);  shadow.afterFrame(engine, frame)       Rust frame, compare
//   shadow.stop()
//
// On the first difference the Shadow stops comparing (the engines no longer hold the same state:
// every later frame would repeat the same difference), writes a difference report (both full
// dumps, the documents, the last frames) and says so in its status. A caught Rust panic, a refused
// input or an exceeded cost budget stops it the same way; the C++ engine is never affected.
//
// Built without the Rust engine (VIGIL_RUST_ENGINE=OFF), every call is a no-op and the status says
// "not in this build".

#include "../detection/engine.h"
#include "rust_engine.h"

#include <cstdint>
#include <deque>
#include <memory>
#include <string>
#include <vector>

namespace vigil::shadow {

enum class ShadowState {
    NotBuilt,    // this binary does not contain the Rust engine
    Off,         // switched off (diagnostics.engineShadow) or never started
    Running,     // comparing every frame; no difference so far
    Different,   // a difference was found; comparison stopped
    Stopped,     // stopped for another reason (see `reason`): panic, refused input, budget, ABI
};

struct ShadowStatus {
    ShadowState state = ShadowState::Off;
    std::string reason;              // why Off / Stopped / Different, one line, no player names
    std::string buildInfo;           // vigil_rs build information
    std::uint32_t abi = 0;
    std::uint64_t frames = 0;        // frames compared
    std::uint64_t slotsCompared = 0; // sweep slots compared
    std::uint32_t differences = 0;   // 0 or 1 (comparison stops at the first)
    std::uint64_t differenceFrame = 0;
    long long differenceTick = 0;
    std::string differenceKind;      // "pulse", "sweep slot 4", "marks", "configuration", …
    std::string reportPath;          // the difference report, when one was written
    double avgMicros = 0.0;          // comparison cost per frame (the other engine's frame + digests)
    double peakMicros = 0.0;
};

struct ShadowOptions {
    std::string reportDirectory;     // where difference reports go (empty: none are written)
    std::string version;             // product version and build, for reports
    std::string driver = "C++";      // which engine drives the product (said in reports)
    std::size_t frameRing = 200;     // frames kept for a difference report
    std::size_t sweepPeriod = 100;   // every sweep slot is compared at least every this many frames
    double budgetMicros = 2000.0;    // average shadow cost per frame above which the shadow suspends
    std::size_t budgetWindow = 200;  // frames the average is taken over (0: no budget)
};

// Everything a difference report holds (RUST_PLAN §6.3): written by the shadow (C++ drives) and by
// the engine host's standby comparison (Rust drives). Contains player names.
struct DifferenceReport {
    std::string directory, version, buildInfo, driver;
    std::uint32_t abi = 0;
    std::uint64_t frame = 0;
    long long tick = 0;
    std::string kind, historyNote;
    std::string cppDump, rustDump, configDocument, marksDocument;
    std::vector<const detection::WorldFrame*> lastFrames;   // oldest first
};
// Writes shadow/difference-<local time>.txt; returns its path ("" when none was written).
std::string writeDifferenceReport(const DifferenceReport& report);

class Shadow {
public:
    Shadow();
    ~Shadow();
    Shadow(const Shadow&) = delete;
    Shadow& operator=(const Shadow&) = delete;

    // Whether this binary contains the Rust engine.
    static bool built();

    void configure(const ShadowOptions& options) { options_ = options; }
    // After the C++ engine's paths are set and before its first resetSession. `historyBytes` is
    // what the C++ engine read from its history file (null: there was no file). Returns false (and
    // says why in status()) when the shadow cannot start; the C++ engine is unaffected either way.
    bool start(const detection::Engine& cpp, const std::string* historyBytes);
    // Leaves the shadow off for this run (the kill switch), with the reason shown in Diagnostics.
    void disable(const std::string& why);
    void resetSession(const detection::Engine& cpp, double nowMs);
    void worldChanged(const detection::Engine& cpp);
    void beforeFrame(const detection::Engine& cpp);
    void afterFrame(const detection::Engine& cpp, const detection::WorldFrame& frame);
    void stop();

    const ShadowStatus& status() const { return status_; }
    bool comparing() const { return status_.state == ShadowState::Running; }

    // The marks as the format-2 document Marks::save would write for them (what the Rust engine is
    // given whenever the C++ marks change).
    static std::string marksDocument(const detection::Marks& marks);

private:
    struct Impl;
    // Hands the Rust engine the C++ engine's configuration and marks if either changed since it
    // last did; run before every frame, world change and session reset.
    void sync(const detection::Engine& cpp);
    void difference(const detection::Engine& cpp, const std::string& kind);
    void halt(const std::string& reason);
    bool ok(bool succeeded);   // a failed Rust call stops the shadow with its reason
    void compareState(const detection::Engine& cpp, const char* where, bool sweep);

    ShadowOptions options_;
    ShadowStatus status_;
    std::unique_ptr<Impl> impl_;
};

}  // namespace vigil::shadow
