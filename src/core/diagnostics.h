#pragma once
// Vigil — the hidden diagnostics switches read when the DLL loads (RUST_PLAN.md P9, P9_PLAN.md D12, §4.2,
// §4.3), before the settings registry exists: which runtime drives, whether the JNI shadow runs, whether
// the runtime tape records. They are also registered (with no group, so Settings does not show them) by
// Runtime::registerSettings, so config.json keeps them; a change takes effect at the next game start.
//
//   diagnostics.runtime     0 = this release's default (the Rust runtime since 1.0-dev.34), 1 = C++, 2 = Rust
//   diagnostics.jniShadow   the Rust adapter reads beside the C++ one and compares (default on)
//   diagnostics.recordTape  record the runtime tape to <data>\tapes (default off; capped at 10 min, 256 MB)

#include <string>

namespace vigil {
class Settings;
}

namespace vigil::diagnostics {

constexpr const char* kRuntimeKey = "diagnostics.runtime";
constexpr const char* kJniShadowKey = "diagnostics.jniShadow";
constexpr const char* kRecordTapeKey = "diagnostics.recordTape";

enum class Runtime { Default = 0, Cpp = 1, Rust = 2 };

// Whether `runtime` asks for the Rust runtime: it is the default, C++ only the hidden fallback.
constexpr bool wantsRust(Runtime runtime) { return runtime != Runtime::Cpp; }

struct Switches {
    Runtime runtime = Runtime::Default;
    bool jniShadow = true;
    bool recordTape = false;
};

// The switches in config.json's text (its "settings" object), with the registry's rules: a boolean from
// true/false or a number (non-zero); the runtime from a number (rounded, clamped to 0-2) or a boolean.
// Anything missing or unreadable keeps its default.
Switches parse(const std::string& configText);

// parse() of the file at `configPath`; the defaults when it cannot be read.
Switches read(const std::string& configPath);

// Registers the three switches in `settings` (no group: not shown in Settings).
void registerSettings(Settings& settings);

}  // namespace vigil::diagnostics
