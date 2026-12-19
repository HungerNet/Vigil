#pragma once
// Vigil — the bridge between the settings registry (core/settings.h) and the engine's
// configuration (config.h), RUST_PLAN.md P1.
//
// The engine declares its parameters in its ConfigSchema and runs on EngineConfig snapshots; it
// never sees the registry. Hosts that persist and display parameters (the DLL runtime, the UI
// preview) use this file to:
//
//   1. registerEngineSettings  declare every engine parameter in the registry, with its label,
//                              tooltip, range and warning, in schema order (the engine host's
//                              declaration, before Settings::load()).
//   2. SettingsSync::sync      hand the engine a fresh snapshot whenever the registry changed,
//                              at frame boundaries (the top of every Runtime::pump).
//   3. ConfigCache             read the registry's current values as an EngineConfig without
//                              touching the engine (the UI, so a toggle shows the same frame).
//
// The Sensitivity presets are the Rust interface's (vigil-app); since the P7D completion no C++ check
// model exists to apply them here.
//
// This is the only file under src/detection that may include core/settings.h
// (tools/ci/validate_repo.py engine-globals).

#include "../core/settings.h"
#include "config.h"

#include <cstdint>
#include <memory>

namespace vigil::detection {

// Declares every parameter of `schema` in `registry` (idempotent: a key that already exists keeps
// its value; its metadata is refreshed).
void registerEngineSettings(Settings& registry, const ConfigSchema& schema);

// A snapshot of the registry's current values for `schema`. A parameter missing from the
// registry keeps its default. Values are copied bit for bit.
EngineConfig configFromSettings(const Settings& registry, const std::shared_ptr<const ConfigSchema>& schema);

// The registry's values as an EngineConfig, rebuilt only when the registry changes
// (Settings::revision) or the schema does.
class ConfigCache {
public:
    const EngineConfig& get(const Settings& registry, const std::shared_ptr<const ConfigSchema>& schema);

private:
    std::uint64_t revision_ = 0;
    const ConfigSchema* schema_ = nullptr;
    EngineConfig config_;
};

// Keeps one engine's configuration in step with the registry. Call between frames; returns true
// when a new snapshot was handed to the engine.
class SettingsSync {
public:
    // A fresh snapshot of `schema` (the host's, the Rust engine's declaration) in `out` when the registry
    // or the schema changed; the caller hands it to the host (EngineHost::setConfig).
    bool sync(const std::shared_ptr<const ConfigSchema>& schema, const Settings& registry, EngineConfig& out);

private:
    std::uint64_t revision_ = 0;
    const ConfigSchema* schema_ = nullptr;
};

}  // namespace vigil::detection
