#pragma once
// Vigil — the engine host (RUST_PLAN.md P5; P5_PLAN.md §3, P5_COMPLETION_PLAN.md §3.2): the Rust
// engine behind Vigil.
//
// The Rust engine (rust_engine.h, the C ABI in vigil_rs.h) receives the frames, owns the user's
// files (marks, history, journal) and queues its "detections" log lines, which the host writes with
// core/log. Since the P7D completion (P7D_COMPLETION_PLAN.md §3.2) nothing on the C++ side holds a copy
// of its state: the runtime reads it through the queries (ABI 7, engine_queries.h) and the Rust
// interface reads and edits it directly (ui_driver.h).
//
// The host is in one of four states:
//
//   Running      the Rust engine started and runs
//   Restarted    it failed while running (a caught panic, a refusal, a configuration other than the
//                one it was given — checked by its digest after every call) and a fresh Rust engine
//                took over with a new session, as after /vigil reset — at most `restarts` times per
//                game start
//   Stopped      it failed again (or the restart failed): no detection for the rest of this game
//                start; the interface's standby store loads the marks file and saves the user's
//                edits itself (P7C D5), so none is lost
//   Unavailable  the Rust engine could not start: no detection in this game start; the interface's
//                standby store loads and saves the marks file (Records work as always)
//
// Host calls (game/runtime.cpp; the tools and tests do the same), all on the client thread:
//
//   host.initialize()                                  the declaration: the Rust engine's (schema())
//   (the registry registers host.schema(); settings are loaded)
//   host.setConfig(config)                             the configuration (SettingsSync against
//                                                      host.schemaPtr()); pushed before the next call
//   host.start(files, options, now)                    the Rust engine starts with the configuration
//                                                      and the files; the session is reset at `now`
//   per pump:  host.setConfig(…) when the registry changed
//              host.worldChanged() / host.frame(f) / host.resetSession(now)
//              host.queryState() / queryAlerts(after) / queryPlayers()   what the runtime reads
//   host.shutdown()                                    the history flushed, the engine stopped
//
// engineGeneration() changes when a fresh Rust engine replaced a failed one: its session and its alert
// sequence start over.

#include "../detection/config.h"
#include "../detection/types.h"
#include "engine_queries.h"
#include "rust_engine.h"

#include <cstdint>
#include <functional>
#include <memory>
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
    std::uint64_t queries = 0;      // the runtime's reads the Rust engine answered (cached answers not counted)
    // What the host adds per frame beyond the Rust engine's own frame (inputs, configuration, log).
    double avgMicros = 0.0, peakMicros = 0.0;
    std::string declaration;        // "rust", or why the Rust declaration could not be used
};

// The digest of a configuration's values (vigil-detection digest.rs `config`, VIGIL_RS_DIGEST_CONFIG): the
// host proves with it that the Rust engine runs the configuration it was given.
std::uint64_t configDigest(const detection::EngineConfig& config);

class EngineHost {
public:
    EngineHost();
    ~EngineHost();
    EngineHost(const EngineHost&) = delete;
    EngineHost& operator=(const EngineHost&) = delete;

    // Reads the Rust engine's declaration (vigil_rs_schema_document, its warning predicates through
    // vigil_rs_schema_warns) and checks that it parsed exactly. If it cannot (a library of another ABI),
    // the declaration is empty, the reason is in status().declaration and no Rust engine starts.
    void initialize();

    // The engine's declaration (the settings registry registers it) and the configuration the Rust
    // engine runs, pushed before the next call. A configuration of another, compatible schema object is
    // re-based on this one.
    const detection::ConfigSchema& schema() const { return *schema_; }
    const std::shared_ptr<const detection::ConfigSchema>& schemaPtr() const { return schema_; }
    void setConfig(const detection::EngineConfig& config);
    const detection::EngineConfig& config() const { return config_; }

    // Starts the Rust engine with the configuration and the files and resets the session at `nowMs`.
    // Returns true when the Rust engine runs.
    bool start(const HostFiles& files, const HostOptions& options, double nowMs);

    std::uint64_t engineGeneration() const { return generation_; }
    EngineState state() const { return state_; }
    bool running() const { return !closed_ && (state_ == EngineState::Running || state_ == EngineState::Restarted); }

    void worldChanged();
    void frame(const detection::WorldFrame& frame);
    void resetSession(double nowMs);
    void shutdown();

    // The runtime's reads, answered by the Rust engine (none when no engine runs). The state and the
    // players are cached until the next host call or noteExternalChange(); the references stay valid
    // until then.
    const RuntimeState& queryState();
    std::vector<RuntimeAlert> queryAlerts(std::uint64_t after);
    const std::vector<RuntimePlayer>& queryPlayers();
    // Something outside the host's calls changed the engine (the interface applied the user's marks
    // edits in a frame: ui_driver.cpp): the next query reads it afresh.
    void noteExternalChange() { ++revision_; }

    HostStatus status() const;

    // Offline harnesses and tests: the Rust engine itself (digests, dumps, parity readouts, marks edits).
    RustEngine& rust() { return rust_; }
    // Called after every Rust call, before its log is written (fault injection: tools/shadow, tests).
    std::function<void(RustEngine& rust)> afterRustCall;

private:
    enum class Op { Frame, World, Reset };

    bool startRust();
    void call(Op op, const detection::WorldFrame* f, double nowMs);
    bool pushConfig();
    bool verifyConfig();
    bool writeLog();
    void failed(const std::string& reason, Op op, const detection::WorldFrame* f, double nowMs);
    void stop(const std::string& reason);
    bool rustQuery(std::uint32_t kind, std::uint64_t arg, std::string& out);

    HostFiles files_;
    HostOptions options_;
    RustEngine rust_;
    std::shared_ptr<const detection::ConfigSchema> schema_;   // the declaration (the Rust engine's)
    std::string declaration_;                   // "rust", or why it could not be used
    detection::EngineConfig config_;            // what the Rust engine runs

    // The queries.
    std::uint64_t revision_ = 1;                // advanced by every call and external change
    std::uint64_t stateRev_ = 0, playersRev_ = 0;
    RuntimeState stateCache_;
    std::vector<RuntimePlayer> playersCache_;
    std::uint64_t queries_ = 0;

    EngineState state_ = EngineState::Unavailable;
    bool closed_ = false;                       // shutdown() ran
    std::string reason_;
    std::uint32_t restarts_ = 0;
    std::uint64_t generation_ = 0;
    std::string failure_;                       // why the last Rust step failed

    // The configuration pushed to the Rust engine.
    bool configPushed_ = false;
    std::uint64_t pushedConfig_ = 0;

    // Frames and host cost; the last frame's time (where a restart after a world change resets).
    std::uint64_t frames_ = 0;
    std::uint64_t timedFrames_ = 0;
    double hostMicros_ = 0.0, hostPeak_ = 0.0;
    double lastFrameMs_ = 0.0;
};

}  // namespace vigil::shadow
