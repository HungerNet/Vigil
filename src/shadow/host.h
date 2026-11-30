#pragma once
// Vigil — the engine host (RUST_PLAN.md P5; P5_PLAN.md §3, P5_COMPLETION_PLAN.md §3.2): the Rust
// engine behind Vigil, and the view the UI reads.
//
// The Rust engine (rust_engine.h, the C ABI in vigil_rs.h) receives the frames, owns the user's
// files (marks, history, journal) and queues its "detections" log lines, which the host writes with
// core/log. The UI reads the view — a detection::Engine that never computes, holding the Rust
// engine's state (view.h) — proven equal to it after every call with the shadow digests (digest.h):
// a mismatch gets a full update, checked in every slot; a second mismatch is a failure.
//
// Since the C++ engine was removed the host is in one of four states:
//
//   Running      the Rust engine started and runs
//   Restarted    it failed while running (a caught panic, a refusal, a view it cannot be shown
//                through) and a fresh Rust engine took over with a new session, as after
//                /vigil reset — at most `restarts` times per game start
//   Stopped      it failed again (or the restart failed): no detection for the rest of this game
//                start; the view keeps its last state and the UI-side marks store saves the user's
//                edits itself, so none is lost
//   Unavailable  the Rust engine could not start: no detection in this game start; the marks store
//                loads and saves the marks file (Records work as always)
//
// Host calls (game/runtime.cpp; the tools and tests do the same), all on the client thread:
//
//   host.initialize()                                  the view declares the parameters
//   (the registry registers host.engine().schema(); settings are loaded)
//   host.start(files, options, configure, now)         configure(engine()) sets the configuration;
//                                                      the Rust engine starts with the files; the
//                                                      session is reset at `now`
//   per pump:  settingsSync.sync(host.engine(), …)     the view gets the registry's snapshot
//              host.worldChanged() / host.frame(f) / host.resetSession(now)
//   host.shutdown()                                    the history flushed, the engine stopped
//
// engine() is always the same object (the view). engineGeneration() changes when a fresh Rust engine
// replaced a failed one: its session and its alert sequence start over.

#include "../detection/engine.h"
#include "rust_engine.h"

#include <cstdint>
#include <functional>
#include <string>
#include <vector>

namespace vigil::shadow {

enum class EngineState { Unavailable, Running, Restarted, Stopped };

struct HostFiles {
    std::string historyPath;        // history/players.json
    std::string marksPath;          // history/marks.json
    std::string journalDirectory;   // sessions/
};

struct HostOptions {
    std::size_t sweepPeriod = 100;   // every sweep slot of the view is checked at least every this many frames
    bool verifyEverySlot = false;    // offline: every sweep slot after every call
    int restarts = 1;                // fresh Rust engines a game start may use after failures
    // Where the Rust engine's log lines go (default: core/log).
    std::function<void(const std::string& channel, const std::string& message)> log;
};

struct HostStatus {
    EngineState state = EngineState::Unavailable;
    std::string reason;             // why it restarted, stopped or is unavailable (one line, no player names)
    std::uint32_t restarts = 0;
    std::string rustBuild;
    std::uint32_t abi = 0;
    std::uint64_t frames = 0;       // frames the Rust engine ran
    // The view: updates applied, their bytes, digest checks and sweep slots verified, and repairs
    // (a full update after a check failed).
    std::uint64_t viewUpdates = 0, viewBytes = 0, viewChecks = 0, viewSlots = 0;
    std::uint32_t viewRepairs = 0;
    std::string lastRepair;
    // What the host adds per frame beyond the Rust engine's own frame (inputs, view, checks, log).
    double avgMicros = 0.0, peakMicros = 0.0;
};

class EngineHost {
public:
    EngineHost();
    ~EngineHost();
    EngineHost(const EngineHost&) = delete;
    EngineHost& operator=(const EngineHost&) = delete;

    void initialize();

    // Calls `configure` on engine() (the settings sync), starts the Rust engine with the files and
    // resets the session at `nowMs`. Returns true when the Rust engine runs.
    bool start(const HostFiles& files, const HostOptions& options, const std::function<void(detection::Engine&)>& configure,
               double nowMs);

    detection::Engine& engine() { return view_; }
    const detection::Engine& engine() const { return view_; }
    std::uint64_t engineGeneration() const { return generation_; }
    EngineState state() const { return state_; }
    bool running() const { return !closed_ && (state_ == EngineState::Running || state_ == EngineState::Restarted); }

    void worldChanged();
    void frame(const detection::WorldFrame& frame);
    void resetSession(double nowMs);
    void shutdown();

    HostStatus status() const;

    // Offline harnesses and tests.
    RustEngine& rust() { return rust_; }
    // Called with every view update before it is applied (fault injection: tools/shadow, tests).
    std::function<void(std::string& update)> tamperView;
    // Called after every Rust call, before the view is updated (fault injection: tools/shadow, tests).
    std::function<void(RustEngine& rust)> afterRustCall;

private:
    enum class Op { Frame, World, Reset };
    struct Digests {
        std::uint64_t pulse = 0, marks = 0, slots = 0;
        std::vector<std::pair<std::uint64_t, std::uint64_t>> sweep;   // (slot, digest)
    };

    bool startRust();
    void call(Op op, const detection::WorldFrame* f, double nowMs);
    bool pushConfig();
    bool pushMarks();
    bool writeLog();
    bool rustDigests(bool sweep, bool everySlot, Digests& d);
    std::string viewMismatch(const Digests& d);
    bool syncView(bool sweep);
    void failed(const std::string& reason, Op op, const detection::WorldFrame* f, double nowMs);
    void stop(const std::string& reason);
    std::uint64_t viewMarksDigest();

    HostFiles files_;
    HostOptions options_;
    detection::Engine view_;                    // what the UI reads
    RustEngine rust_;
    EngineState state_ = EngineState::Unavailable;
    bool closed_ = false;                       // shutdown() ran
    std::string reason_;
    std::uint32_t restarts_ = 0;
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

    // Frames and host cost.
    std::uint64_t frames_ = 0;
    std::uint64_t timedFrames_ = 0;
    double hostMicros_ = 0.0, hostPeak_ = 0.0;
};

}  // namespace vigil::shadow
