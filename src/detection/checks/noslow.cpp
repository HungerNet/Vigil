// NoSlow — moving at full speed while using an item.
//
// Item use multiplies movement input by 0.2 and ends sprinting. Two indicators: the sprint flag
// staying on during use, and ground speed that stays high long after use began. Speeds are
// update-aware (a lag catch-up while eating is not "fast"), and the limit includes the momentum
// the player had when use began, decaying with vanilla ground friction.
//
// Declaration only (RUST_PLAN.md P5): the check runs in the Rust engine,
// rust/crates/vigil-detection/src/checks/noslow.rs. This class declares its identity,
// indicators and parameters for the settings registry and the UI.

#include "../check.h"

namespace vigil::detection {
namespace {

class NoSlow final : public Check {
public:
    NoSlow()
        : Check("noslow", "NoSlow", CheckCategory::Movement, "No slowdown while eating, drinking, blocking or drawing a bow",
                "Using an item slows movement to a fifth and ends sprinting. Vigil flags players who keep sprinting "
                "for several ticks while using an item, or who keep moving fast on the ground after their momentum "
                "should have bled off. Lag catch-ups, ice, slime, knockback and server lag are skipped.") {
        defAlert_ = 70.f;
        defHalfLife_ = 30.f;
        defMinEvidence_ = 3;
    }

protected:
    void registerSettings() override {
        addIndicator("sprint", "Sprinting while using", "The sprint flag stayed on during item use.", 0.8f);
        addIndicator("speed", "Speed while using", "Ground speed during item use exceeds the vanilla limit.", 1.2f);
        const ParamId sprintTicks = addInt("sprintTicks", "Sprint overlap", 8, {3, 30, 1, 0, "ticks"},
                                           "Consecutive ticks of sprinting during item use before it counts as evidence. A legitimate "
                                           "player's sprint flag can lag item use by a tick or two.");
        preset(sprintTicks, 12, 8, 6);
        const ParamId speedLimit = addFloat("speedLimit", "Speed limit", 0.17, {0.08, 0.3, 0.005, 3, "b/tick"},
                                            "Ground speed during item use above which it counts as evidence. Vanilla item-use "
                                            "walking is about 0.06 b/tick.");
        preset(speedLimit, 0.20, 0.17, 0.14);
    }
};

}  // namespace

std::unique_ptr<Check> makeNoSlow() { return std::make_unique<NoSlow>(); }

}  // namespace vigil::detection
