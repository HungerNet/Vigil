#pragma once
// Vigil — runtime version protection (PLAN.md §10, docs/RELEASE_PROCESS.md).
//
// Three artifacts must agree: Vigil.exe, the Vigil.dll embedded in it, and the copy extracted to
// %LOCALAPPDATA%\Vigil\runtime. A fourth may already exist: a Vigil runtime loaded in the game by
// an earlier launch, possibly of another version. Every check compares the product version and
// the build ID that the build stamps into both binaries' version resources.
//
//   exe ↔ embedded      Vigil.exe --self-check, and before every extraction
//   embedded ↔ extracted SHA-256 of the file on disk equals the embedded bytes
//   extracted ↔ running  the launcher reads the runtime already in the game (shared info block,
//                        or the loaded module's version resource for runtimes before 1.0-dev.9)
//   running ↔ running    a per-process mutex: a second Vigil runtime never starts in one game
//
// This file is the runtime's half (inside the game, Vigil.dll). The launcher's half — reading a running
// runtime, the failure channel, the comparison, the version resource, the hash — is Rust since P8
// (rust/crates/vigil-launcher/src/guard.rs; the C++ half was removed at the P8 completion). The kernel
// objects both halves share are `Local\Vigil.<kind>.<pid>` (docs/ARCHITECTURE.md, invariant 13).

#include <windows.h>

#include <string>

namespace vigil::platform {

// What a running runtime published.
struct RuntimeInfo {
    std::string version;   // "1.0-dev.9"
    std::string build;     // "<commit>.<time>", empty for runtimes older than 1.0-dev.9
    bool known() const { return !version.empty(); }
};

// Claims "the Vigil runtime of this process" and publishes this runtime's version and build so a
// later launcher can read them. Returns false when another Vigil runtime already holds the claim;
// `holder` then receives what that runtime published (if anything).
bool claimRuntime(const char* version, const char* build, RuntimeInfo& holder);
// Writes a short reason into the launcher's failure channel (if the launcher created one).
void publishFailureReason(DWORD pid, const std::string& reason);
// Sets the launcher's event `Local\Vigil.<kind>.<this process>` ("Ready" once Vigil runs, "Failed" when
// it gives up). False when no launcher created it (a manual injection). Shared by dllmain.cpp, the
// runtime and the launcher instruments' probe (tests/launcher), so they signal with the same code.
bool signalLauncher(const wchar_t* kind);

}  // namespace vigil::platform
