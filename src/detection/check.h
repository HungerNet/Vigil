#pragma once
// Vigil detection framework — check declarations.
//
// A check observes player tracks and attributed combat events and emits evidence through its
// indicators; it never decides on its own that a player is cheating. The checks run in the Rust
// engine (rust/crates/vigil-detection/src/checks); since the C++ engine was removed (RUST_PLAN.md
// P5) a Check here is the check's declaration, which the settings registry and the UI read: its
// identity and explanation, its indicators, its parameters with their ranges, presets and warnings
// (registerAll), and the signals it needs. The Rust engine declares the same (proven against
// tests/fixtures/engine-schema.json and checks.json).

#include "config.h"
#include "evidence.h"

#include <algorithm>
#include <memory>
#include <string>
#include <vector>

namespace vigil::detection {

enum class CheckCategory { Combat, Movement, World };

inline const char* categoryName(CheckCategory c) {
    switch (c) {
        case CheckCategory::Combat: return "Combat";
        case CheckCategory::Movement: return "Movement";
        default: return "World";
    }
}

struct Indicator {
    std::string id;
    std::string name;
    std::string description;
    float defaultWeight = 1.f;
    ParamId enabled = kNoParam;
    ParamId weight = kNoParam;
};

// A parameter the Sensitivity presets set together (values for Relaxed, Balanced, Strict).
struct PresetEntry {
    ParamId param;
    double relaxed, balanced, strict;
};

class Check {
public:
    Check(std::string id, std::string name, CheckCategory category, std::string summary, std::string about);
    virtual ~Check() = default;

    // Declares common + check-specific parameters in `schema`. Called once by Engine::initialize.
    void registerAll(ConfigSchema& schema);

    const std::string& id() const { return id_; }
    const std::string& name() const { return name_; }
    const std::string& summary() const { return summary_; }   // one line
    const std::string& about() const { return about_; }       // how it works (UI info panel)
    CheckCategory category() const { return category_; }
    int index() const { return index_; }
    void setIndex(int i) { index_ = i; }

    // Parameter reads from a snapshot (the one the model holds, or one the UI built from the registry).
    bool enabled(const EngineConfig& c) const { return enabled_ != kNoParam && c.b(enabled_); }
    ConfidenceParams confidenceParams(const EngineConfig& c) const;
    const std::vector<Indicator>& indicators() const { return indicators_; }
    bool indicatorOn(const EngineConfig& c, int i) const;
    float indicatorWeight(const EngineConfig& c, int i) const;
    bool debug(const EngineConfig& c) const { return debug_ != kNoParam && c.b(debug_); }
    bool samplingOn(const EngineConfig& c) const { return samplingEnabled_ != kNoParam && c.b(samplingEnabled_); }
    int samplingInterval(const EngineConfig& c) const { return samplingInterval_ != kNoParam ? std::max(1, c.i(samplingInterval_)) : 1; }
    double samplingRadius(const EngineConfig& c) const { return samplingRadius_ != kNoParam ? c.value(samplingRadius_) : 0.0; }
    // Whether the check may be sampled (sampling skips ticks; checks that judge hits are never sampled).
    virtual bool supportsTickSampling() const { return true; }

    std::string settingsPrefix() const { return "checks." + id_ + "."; }
    // Sensitivity presets: the preset choice parameter and the parameters it controls. Applying a
    // preset writes the registry (config_binding.h: applyPreset).
    ParamId presetParam() const { return preset_; }
    const std::vector<PresetEntry>& presets() const { return presets_; }
    bool isPresetControlled(ParamId p) const;
    // The schema this check declared its parameters in (null before registerAll).
    const ConfigSchema* schema() const { return schema_; }
    // Signals the check needs from the adapter; shown in the UI when missing.
    virtual std::vector<std::string> requirements() const { return {}; }

protected:
    virtual void registerSettings() {}
    int addIndicator(const std::string& id, const std::string& name, const std::string& description, float weight);
    ParamId addFloat(const std::string& key, const std::string& label, double def, ParamRange r, const std::string& tip,
                     const std::string& group = "Detection", bool advanced = false);
    ParamId addInt(const std::string& key, const std::string& label, int def, ParamRange r, const std::string& tip,
                   const std::string& group = "Detection", bool advanced = false);
    ParamId addBool(const std::string& key, const std::string& label, bool def, const std::string& tip,
                    const std::string& group = "Detection", bool advanced = false);
    // The declaration of one of this check's parameters (to attach a warning while registering).
    ParamSpec& spec(ParamId p) { return schema_->spec(p); }
    void preset(ParamId p, double relaxed, double balanced, double strict);

    // Defaults for the common confidence settings; override in constructor before registerAll.
    float defAlert_ = 70.f, defHalfLife_ = 30.f, defCooldown_ = 20.f, defWindow_ = 60.f;
    int defMinEvidence_ = 3, defMinIndicators_ = 1;

private:
    std::string id_, name_, summary_, about_;
    CheckCategory category_;
    int index_ = -1;
    ConfigSchema* schema_ = nullptr;
    std::vector<Indicator> indicators_;
    std::vector<PresetEntry> presets_;

    ParamId enabled_ = kNoParam;
    ParamId preset_ = kNoParam;
    ParamId alert_ = kNoParam;
    ParamId halfLife_ = kNoParam;
    ParamId minEvidence_ = kNoParam;
    ParamId minIndicators_ = kNoParam;
    ParamId window_ = kNoParam;
    ParamId cooldown_ = kNoParam;
    ParamId gain_ = kNoParam;
    ParamId samplingEnabled_ = kNoParam;
    ParamId samplingInterval_ = kNoParam;
    ParamId samplingRadius_ = kNoParam;
    ParamId debug_ = kNoParam;
};

}  // namespace vigil::detection
