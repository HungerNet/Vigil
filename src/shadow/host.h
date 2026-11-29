#pragma once
// Vigil — the engine host (RUST_PLAN.md P5, P5_PLAN.md §3): which engine drives Vigil, and the
// other one beside it.
//
//   Rust mode (the default)   The Rust engine (rust_engine.h) drives: it receives the frames, owns
//                             the user's files (marks, history, journal) and queues its log lines,
//                             which the host writes with core/log. The UI reads the view — a
//                             detection::Engine that never computes, holding the Rust engine's
//                             state (view.h), proven equal to it after every call with the P4
//                             digests. The C++ engine runs beside it as the standby (no path, its
//                             log diverted), receives the same inputs and is compared after every
//                             frame; if the Rust engine fails, the standby takes over in the same
//                             pump (failover).
//   C++ mode (the fallback)   `diagnostics.cppEngine` in config.json, a build without the Rust
//                             engine, or a Rust engine that cannot start: exactly P4 — the C++
//                             engine drives with its files, the Rust engine runs beside it as a
//                             pathless shadow (shadow.h).
//
// Host calls (game/runtime.cpp; tools/shadow/shadow.cpp offline), all on the client thread:
//
//   host.initialize()                                  both C++ engines declare their parameters
//   (the registry registers host.declaration().schema(); settings are loaded)
//   host.start(files, options, configure, now)         decides the mode, configure(engine()) sets the
//                                                      configuration, files are opened, session reset
//   per pump:  settingsSync.sync(host.engine(), …)     the UI's engine gets the registry's snapshot
//              host.worldChanged() / host.frame(f) / host.resetSession(now)
//   host.shutdown()                                    history flushed, engines stopped
//
// engine() is what the UI and the runtime read; it changes (engineGeneration()) only at a failover.

#include "../detection/engine.h"
#include "rust_engine.h"
#include "shadow.h"

#include <cstdint>
#include <deque>
#include <functional>
#include <memory>
#include <string>
#include <vector>

namespace vigil::shadow {

enum class EngineMode { Rust, Cpp };

struct HostFiles {
    std::string historyPath;        // history/players.json
    std::string marksPath;          // history/marks.json
    std::string journalDirectory;   // sessions/
};

struct HostOptions {
    bool cppEngine = false;          // diagnostics.cppEngine: the C++ engine drives (the fallback)
    bool companion = true;           // diagnostics.engineShadow: the other engine runs beside the driving one
    std::string reportDirectory;     // difference reports (empty: none written)
    std::string version;             // product version and build, for reports
    std::size_t frameRing = 200;     // frames kept for a difference report
    std::size_t sweepPeriod = 100;   // every sweep slot is compared at least every this many frames
    double budgetMicros = 2000.0;    // the companion's average cost per frame above which it stops
    std::size_t budgetWindow = 200;  // frames that average is taken over (0: no budget)
    bool verifyEverySlot = false;    // offline: every sweep slot of the view and the standby after every call
    // Where the Rust engine's log lines go (default: core/log, where the C++ engine writes its own).
    std::function<void(const std::string& channel, const std::string& message)> log;
};

struct HostStatus {
    EngineMode mode = EngineMode::Cpp;   // the engine that drives now
    std::string reason;                 // why the C++ engine drives (empty while the Rust engine does)
    bool failedOver = false;            // the C++ engine took over from the Rust engine in this run
    std::string rustBuild;
    std::uint32_t abi = 0;
    // The view (Rust mode): updates applied, their bytes, digest checks and sweep slots verified,
    // and repairs (a full update after a check failed).
    std::uint64_t viewUpdates = 0, viewBytes = 0, viewChecks = 0, viewSlots = 0;
    std::uint32_t viewRepairs = 0;
    std::string lastRepair;
    // The other engine, compared after every frame: the C++ standby (Rust mode) or the Rust shadow
    // (C++ mode). P4's status, unchanged in meaning.
    ShadowStatus parity;
    // What the host adds per frame beyond the driving engine's own frame (view, checks, standby).
    double avgMicros = 0.0, peakMicros = 0.0;
};

class EngineHost {
public:
    EngineHost();
    ~EngineHost();
    EngineHost(const EngineHost&) = delete;
    EngineHost& operator=(const EngineHost&) = delete;

    void initialize();
    // The engine whose declaration the settings registry registers (every engine declares the same).
    const detection::Engine& declaration() const { return cpp_; }

    // Decides the mode, calls `configure` on engine() (the settings sync), opens the files and
    // resets the session at `nowMs`. Returns true when the Rust engine drives.
    bool start(const HostFiles& files, const HostOptions& options, const std::function<void(detection::Engine&)>& configure,
               double nowMs);

    detection::Engine& engine() { return *ui_; }
    const detection::Engine& engine() const { return *ui_; }
    std::uint64_t engineGeneration() const { return generation_; }
    EngineMode mode() const { return mode_; }

    void worldChanged();
    void frame(const detection::WorldFrame& frame);
    void resetSession(double nowMs);
    void shutdown();

    HostStatus status() const;

    // Offline harnesses and tests.
    const detection::Engine* standby() const { return standby_ ? &cpp_ : nullptr; }
    RustEngine& rust() { return rust_; }
    // Called with every view update before it is applied (fault injection: tools/shadow).
    std::function<void(std::string& update)> tamperView;
    // Called after every Rust call, before the view is updated (fault injection: tools/shadow).
    std::function<void(RustEngine& rust)> afterRustCall;

private:
    enum class Op { None, Frame, World, Reset };
    struct Digests {
        std::uint64_t pulse = 0, marks = 0, slots = 0;
        std::vector<std::pair<std::uint64_t, std::uint64_t>> sweep;   // (slot, digest)
    };

    bool startRust(const std::function<void(detection::Engine&)>& configure);
    void startCpp(const std::function<void(detection::Engine&)>& configure, const std::string& why);
    void runRust(Op op, const detection::WorldFrame* f, double nowMs);
    void apply(detection::Engine& e, Op op, const detection::WorldFrame* f, double nowMs);
    bool pushInputs();
    bool writeLog();
    bool rustDigests(bool sweep, bool everySlot, Digests& d);
    std::string viewMismatch(const Digests& d);
    bool syncView(bool sweep);
    void compareStandby(const Digests& d, const char* where);
    void standbyDifference(const std::string& kind);
    void stopStandby(ShadowState state, const std::string& reason);
    void failover(const std::string& reason, Op op, const detection::WorldFrame* f, double nowMs, bool standbyRan);
    std::uint64_t viewMarksDigest();
    std::uint64_t standbyMarksDigest();

    HostFiles files_;
    HostOptions options_;
    detection::Engine cpp_;                     // C++ mode: drives · Rust mode: the standby
    detection::Engine view_;                    // Rust mode: what the UI reads
    std::unique_ptr<detection::Engine> fresh_;  // a failover without a standby in agreement
    detection::Engine* ui_ = &cpp_;
    RustEngine rust_;
    Shadow shadow_;                             // C++ mode: the Rust shadow (P4)
    EngineMode mode_ = EngineMode::Cpp;
    std::string reason_;
    bool failedOver_ = false;
    std::uint64_t generation_ = 0;
    std::string failure_;                       // why the last Rust step failed

    // Inputs pushed to the Rust engine.
    bool configPushed_ = false;
    std::uint64_t pushedConfig_ = 0;
    std::uint64_t viewMarksRevision_ = 0;       // the view's marks revision the host last accounted for

    // The view.
    std::uint64_t viewUpdates_ = 0, viewBytes_ = 0, viewChecks_ = 0, viewSlots_ = 0;
    std::uint32_t viewRepairs_ = 0;
    std::string lastRepair_;
    std::uint64_t sweepCursor_ = 0;
    std::uint64_t viewMarksRev_ = ~0ull, viewMarksDig_ = 0;

    // The standby.
    bool standby_ = false;
    ShadowStatus standbyStatus_;
    std::uint64_t standbyMarksRev_ = ~0ull, standbyMarksDig_ = 0;
    std::uint64_t frameIndex_ = 0;
    std::vector<detection::WorldFrame> ring_;
    std::size_t ringNext_ = 0;
    std::string historyNote_;
    std::vector<std::string> standbyLines_;   // the standby's log lines of the current call
    bool rustLogged_ = false;                 // the Rust engine's log lines of the current call were written
    std::deque<double> window_;
    double windowSum_ = 0.0, standbyMicros_ = 0.0;

    // Host cost.
    std::uint64_t timedFrames_ = 0;
    double hostMicros_ = 0.0, hostPeak_ = 0.0;
};

}  // namespace vigil::shadow
