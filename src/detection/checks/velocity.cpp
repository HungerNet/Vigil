// Velocity (Anti-Knockback) — players who do not move when hit.
//
// The hurt animation reaches us at once, but the victim's knockback movement only arrives after
// the victim's own round trip and the server's position relay. Judging a fixed number of ticks
// after the hurt animation therefore reads every high-ping victim as "did not move". This check
// waits for the victim's response window (tab-list ping, or a conservative default), requires
// position updates from after the earliest possible response, and compares the rise and the push
// with what vanilla physics guarantees for that hit.
//
// Declaration only (RUST_PLAN.md P5): the check runs in the Rust engine,
// rust/crates/vigil-detection/src/checks/velocity.rs. This class declares its identity,
// indicators and parameters for the settings registry and the UI.

#include "../check.h"

namespace vigil::detection {
namespace {

class Velocity final : public Check {
public:
    Velocity()
        : Check("velocity", "Velocity", CheckCategory::Combat, "Reduced or cancelled knockback",
                "Knockback lifts a grounded player about 0.4 blocks per tick and pushes them away from the attacker. "
                "Vigil waits for the victim's response to arrive (their ping plus the server's relay) and compares "
                "the rise and push with vanilla physics. Hits that may not be melee, and victims who are burning, "
                "against a wall, under a ceiling, in water, cobwebs or on ladders, are skipped.") {
        defAlert_ = 70.f;
        defHalfLife_ = 45.f;
        defMinEvidence_ = 3;
    }
    bool supportsTickSampling() const override { return false; }
    std::vector<std::string> requirements() const override { return {"Server positions", "Hurt animations", "Player latency"}; }

protected:
    void registerSettings() override {
        addIndicator("vertical", "Vertical knockback",
                     "The victim barely rose after a hit that lifts any grounded player.", 1.5f);
        addIndicator("horizontal", "Horizontal knockback",
                     "The victim was not pushed away from the attacker.", 1.0f);
        addInt("evalTicks", "Observation window", 5, {3, 10, 1, 0, "ticks"},
               "How many ticks of the victim's response are observed, after their latency.");
        const ParamId minRise = addFloat("minRise", "Minimum rise", 0.12, {0.02, 0.4, 0.01, 2, "blocks"},
                                         "A grounded victim rising less than this after a hit counts as evidence. Vanilla knockback "
                                         "rises over 0.6 blocks.");
        preset(minRise, 0.07, 0.12, 0.18);
        const ParamId minPush = addFloat("minPush", "Minimum push", 0.15, {0.02, 0.6, 0.01, 2, "blocks"},
                                         "Displacement away from the attacker below which the push counts as cancelled.");
        preset(minPush, 0.08, 0.15, 0.22);
    }
};

}  // namespace

std::unique_ptr<Check> makeVelocity() { return std::make_unique<Velocity>(); }

}  // namespace vigil::detection
