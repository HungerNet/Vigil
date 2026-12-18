#pragma once
// Vigil — what the interface needs from its host (the game runtime or the preview harness), and the
// runtime's status it shows. Moved from the C++ interface's src/ui/app.h when that interface was
// removed (RUST_PLAN.md P7C-1, P7C_COMPLETION_PLAN.md §3.2): the Rust interface asks for all of it
// through its bridge (rust_ui.h), which answers from a Host. Plain data; no player names in the
// reasons.

#include <cstdint>
#include <string>
#include <vector>

namespace vigil::ui {

// A player's face from their skin texture (u/v in texture space). The hat layer is drawn on top.
struct FaceTexture {
    unsigned int texture = 0;
    float u0 = 8.f / 64.f, v0 = 8.f / 64.f, u1 = 16.f / 64.f, v1 = 16.f / 64.f;
    float hu0 = 40.f / 64.f, hv0 = 8.f / 64.f, hu1 = 48.f / 64.f, hv1 = 16.f / 64.f;
};

struct SignalStatus {
    std::string name;
    bool available = false;
    std::string feeds;        // checks that depend on it
};

// The Rust engine (RUST_PLAN.md P5): Status → Diagnostics "Engine" and "Engine view", and the
// report.
struct EngineInfo {
    // The engine host's state (shadow/host.h).
    enum State { Unavailable, Running, Restarted, Stopped };
    State state = Unavailable;
    std::string reason;            // why it restarted, stopped or is unavailable
    unsigned restarts = 0;
    std::string buildInfo;
    unsigned abi = 0;
    std::uint64_t frames = 0;      // frames the Rust engine ran
    // The view of the Rust engine the runtime reads: updates, bytes, checks, sweep slots, repairs.
    std::uint64_t viewUpdates = 0, viewBytes = 0, viewChecks = 0, viewSlots = 0;
    unsigned viewRepairs = 0;
    double hostAvgMicros = 0.0, hostPeakMicros = 0.0;
};

struct ServicesInfo {
    // The utilities and identity tools (RUST_PLAN P7A): the Rust services' state (shadow/services_driver.h)
    // and the view of the identity service, checked on every section.
    enum State { Unavailable, Running, Restarted, Stopped };
    State state = Unavailable;
    std::string reason;          // why they restarted, stopped or are unavailable
    unsigned restarts = 0;
    std::uint64_t calls = 0, sections = 0, viewChecks = 0, requests = 0;
    double avgMicros = 0.0, peakMicros = 0.0;
    std::string buildInfo;
    unsigned abi = 0;
};

// The interface itself (RUST_PLAN P7C-1, ui_driver.h): its state (Diagnostics "Interface", the report).
struct InterfaceInfo {
    std::string mode;            // "Rust", "Rust · restarted", "Stopped", "Unavailable"
    std::string reason;          // why it restarted, stopped or is unavailable (one line, no player names)
    std::uint64_t frames = 0;    // frames the interface rendered
    double avgMicros = 0.0, peakMicros = 0.0;
};

// Health of the runtime as reported by the host (Status page, rail health card).
struct RuntimeStatus {
    bool hosted = false;               // running inside the game (false in the preview)
    double uptimeSec = 0.0;
    bool jvmAttached = false;
    bool clientPump = false;
    double pumpsPerSecond = 0.0;
    bool presentHook = false;
    int presentSlots = 0;
    double framesPerSecond = 0.0;
    bool inputHook = false;
    bool menuHost = false;             // the screen that hosts the menu could be created
    bool worldHook = false;
    bool worldHookWanted = false;
    bool samplerResolved = false;
    std::vector<SignalStatus> signals;
    bool hypixel = false;
    std::string server;
    bool chatReader = false;
    int chatLines = 0;
    std::string dataDir;
    // Live validation (docs/LIVE_VALIDATION.md).
    std::string runtimeVersion;        // this runtime's version and build
    std::string runtimeBuild;
    int bindingsTotal = 0, bindingsMissing = 0, bindingsObfuscated = 0;
    std::vector<std::string> bindingNotes;   // "missing: isBurning", "posX → s"
    EngineInfo engine;
    ServicesInfo services;
    InterfaceInfo iface;   // not "interface": a macro of the Windows COM headers
};

// Diagnostic trace recording (Status → Diagnostics). Hosts that can't record report !supported.
struct TraceInfo {
    bool supported = false;
    bool active = false;
    std::string path;            // current or last recording
    int frames = 0;
    std::uint64_t bytes = 0;
    std::string stopReason;      // why the last recording stopped
};

// Services the interface needs from its host.
class Host {
public:
    virtual ~Host() = default;
    virtual void reportPlayer(const std::string& name) = 0;     // explicit user action only
    virtual void openFolder(const std::string& path) = 0;
    virtual std::string dataDirectory() const = 0;
    virtual bool connectedToHypixel() const = 0;
    virtual std::string signalSummary() const = 0;              // adapter diagnostics (one line)
    virtual void newSession() = 0;
    virtual RuntimeStatus runtimeStatus() const = 0;
    virtual bool playerFace(const std::string& playerKey, FaceTexture& out) = 0;
    // Diagnostic traces: the frames the engine receives, written to <data>\traces (off by default).
    virtual TraceInfo traceInfo() const { return {}; }
    virtual bool setTraceRecording(bool on) { (void)on; return false; }
};

// The cursor the interface asks for (RustUi::State::cursor: 0 arrow, 1 hand, 2 text, 3 resize).
enum class Cursor { Arrow, Hand, IBeam, Resize };

}  // namespace vigil::ui
