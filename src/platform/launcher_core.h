#pragma once
// Vigil.exe's C++ launcher, its work without its window (RUST_PLAN.md P8, P8_PLAN.md §1.4 A2).
//
// Split out of launcher.cpp unchanged so that its behavior and its frames could be recorded as the
// frozen references the Rust launcher (rust/crates/vigil-launcher) is held to: the worker runs over an
// explicit environment (`Env`), which Vigil.exe fills from the real sources and the harness
// (tools/launcher/launcher_harness.cpp) from temporary folders, a probe process and a test runtime.
// Kept for the P8 switch release as the reference and fallback (VigilLauncherCpp.exe); removed at the
// P8 completion (P8_PLAN.md §2.3).

#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>

#include <atomic>
#include <filesystem>
#include <mutex>
#include <string>

namespace vigil::launcher {

enum class StepState { Pending, Active, Done, Failed };
struct Step {
    const char* title;
    std::string detail;
    StepState state = StepState::Pending;
    double changedAt = 0.0;
};

// Shared between the worker and the window (the window draws a copy).
struct Shared {
    std::mutex mu;
    Step steps[4] = {{"Preparing Vigil", ""}, {"Finding Lunar Client", ""}, {"Starting inside the game", ""}, {"Coming online", ""}};
    bool finished = false;
    bool success = false;
    bool alreadyRunning = false;
    std::string headline = "Starting Vigil";
    std::string message;
    double finishedAt = 0.0;
    bool retry = false;
};

// What the worker reads from the outside world. Vigil.exe: the real folders, the embedded resource,
// every window on the desktop, the default timeouts.
struct Env {
    std::filesystem::path dataDir;       // %LOCALAPPDATA%\Vigil (logs, config.json, legacy migration target)
    std::filesystem::path runtimeDir;    // dataDir\runtime
    std::filesystem::path exePath;       // empty: this executable (legacy data next to it, pinned shortcuts)
    std::filesystem::path pinnedDir;     // empty: %APPDATA%\...\User Pinned\TaskBar
    const void* embedded = nullptr;      // the runtime embedded in this executable (resource 301)
    DWORD embeddedSize = 0;
    std::string version;                 // VIGIL_VERSION_STRING
    std::string build;                   // VIGIL_BUILD_ID
    DWORD onlyPid = 0;                   // harness: consider only this process's windows
    DWORD injectTimeoutMs = 20000;
    DWORD onlineTimeoutMs = 120000;
};

// Seconds since startClock().
void startClock();
double nowSec();

// The runtime embedded in this executable (resource 301).
bool embeddedRuntime(const void*& bytes, DWORD& size);
// The environment Vigil.exe runs in.
Env productEnv();

// The worker: prepare, find the game, start inside it, wait until it is online. Returns when finished
// or when `quit` is set while it waits for the game.
void work(const Env& env, Shared& g, std::atomic<bool>& quit);

// A window's score as the game window (class, title); < 0: not a candidate.
int scoreGameWindow(const char* cls, const char* title);

// Vigil.exe --self-check <report.json>; exit code 0/1.
int selfCheck(const std::wstring& reportPath);

}  // namespace vigil::launcher
