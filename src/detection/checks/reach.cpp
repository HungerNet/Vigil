// Reach — melee hits landed from farther than vanilla allows.
//
// Declaration only (RUST_PLAN.md P5): the check runs in the Rust engine,
// rust/crates/vigil-detection/src/checks/reach.rs. This class declares its identity,
// indicators and parameters for the settings registry and the UI.

#include "../check.h"

namespace vigil::detection {
namespace {

class Reach final : public Check {
public:
    Reach()
        : Check("reach", "Reach", CheckCategory::Combat, "Melee hits from beyond vanilla range",
                "Measures every attributed hit from the attacker's eyes to the nearest point of the victim's hitbox, "
                "taking the closest the two were over the latency window, so the reading is always the most "
                "charitable one. Vanilla reach is 3.00 blocks.") {
        defAlert_ = 70.f;
        defHalfLife_ = 40.f;
        defMinEvidence_ = 3;
    }
    bool supportsTickSampling() const override { return false; }

protected:
    void registerSettings() override {
        addIndicator("distance", "Extended hit", "A hit landed beyond the reach threshold.", 1.0f);
        addIndicator("consistency", "Consistent extension",
                     "Most recent hits sit slightly beyond vanilla range, a signature of small reach boosts.", 0.8f);
        const ParamId threshold = addFloat("threshold", "Reach threshold", 3.30, {3.0, 4.5, 0.05, 2, "blocks"},
                                           "Latency-compensated distance beyond which a single hit counts as evidence.");
        spec(threshold).warning = "Thresholds this close to 3.00 blocks leave almost no room for measurement error.";
        spec(threshold).warnWhen = [](const ParamView& s) { return s.value < 3.15; };
        preset(threshold, 3.45, 3.30, 3.20);
        addFloat("consistentLimit", "Consistency limit", 3.12, {3.0, 3.6, 0.01, 2, "blocks"},
                 "Distance used by the consistency indicator to decide whether a hit is extended.",
                 "Detection", true);
        addFloat("consistentShare", "Consistency share", 0.7, {0.3, 1.0, 0.05, 2, ""},
                 "Fraction of the last 10 hits that must exceed the consistency limit.", "Detection", true);
    }
};

}  // namespace

std::unique_ptr<Check> makeReach() { return std::make_unique<Reach>(); }

}  // namespace vigil::detection
