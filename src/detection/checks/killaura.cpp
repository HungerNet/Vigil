// KillAura — redesigned from first principles.
//
// The previous implementation compared the *local* player's yaw against the bearing to the
// suspect and treated every arm-swing animation tick as a new attack, so it effectively flagged
// anyone who swung near you while you looked at them. This version judges the attacker's own
// aim at attributed hits, using four independent indicators.
//
// Declaration only (RUST_PLAN.md P5): the check runs in the Rust engine,
// rust/crates/vigil-detection/src/checks/killaura.rs. This class declares its identity,
// indicators and parameters for the settings registry and the UI.

#include "../check.h"

namespace vigil::detection {
namespace {

class KillAura final : public Check {
public:
    KillAura()
        : Check("killaura", "KillAura", CheckCategory::Combat,
                "Automated aiming and target selection",
                "For every attributed hit, Vigil reconstructs where the attacker was looking, allowing for latency "
                "and rotation precision, and looks for what a hand cannot do: hits outside the view, two targets in "
                "an instant, snaps that stop dead on the hitbox, and aim locked to a moving target.") {
        defAlert_ = 70.f;
        defHalfLife_ = 45.f;
        defMinEvidence_ = 3;
    }

    bool supportsTickSampling() const override { return false; }

protected:
    void registerSettings() override {
        addIndicator("outside_view", "Hit outside view",
                     "The attacker's aim was far from the victim's hitbox when the hit landed.", 2.0f);
        addIndicator("multi_target", "Multi-target",
                     "Two different players were hit within a few ticks at widely separated angles.", 2.0f);
        addIndicator("snap", "Snap to target",
                     "A large rotation in the ticks before a hit that ends exactly on the target and stops.", 0.8f);
        addIndicator("tracking", "Robotic tracking",
                     "Aim stays locked onto a moving target with near-zero error for a sustained period.", 1.0f);

        const ParamId unambiguous = addBool("unambiguous", "Unambiguous hits only", true,
                                            "Only judge hits where exactly one swinging player could have caused the damage.");
        spec(unambiguous).warning = "Ambiguous hits can be attributed to the wrong player in crowded fights.";
        spec(unambiguous).warnWhen = [](const ParamView& s) { return !s.b(); };
        const ParamId outsideAngle = addFloat("outsideAngle", "View angle limit", 40.0, {15.0, 90.0, 1.0, 0, "°"},
                                              "How far outside the victim's hitbox the attacker's aim may be at the moment of a hit "
                                              "before it counts as evidence.");
        preset(outsideAngle, 55.0, 40.0, 30.0);
        addInt("multiWindow", "Multi-target window", 3, {0, 10, 1, 0, "ticks"},
               "Two hits on different players within this many ticks are compared for multi-targeting.");
        const ParamId multiSeparation = addFloat("multiSeparation", "Target separation", 60.0, {20.0, 180.0, 5.0, 0, "°"},
                                                 "Minimum angle between two victims (as seen by the attacker) for near-simultaneous hits to count.");
        preset(multiSeparation, 75.0, 60.0, 45.0);
        addFloat("snapAngle", "Snap rotation", 45.0, {15.0, 180.0, 5.0, 0, "°"},
                 "Rotation within two ticks before a hit that qualifies as a snap.", "Detection", true);
        addFloat("snapError", "Snap landing error", 3.0, {0.5, 10.0, 0.5, 1, "°"},
                 "A snap must end within this angle of the victim's center.", "Detection", true);
        addFloat("trackError", "Tracking error limit", 1.6, {0.5, 5.0, 0.1, 1, "°"},
                 "Average aim error to the victim's center below which tracking is considered robotic. "
                 "Rotation packets are 1.4° coarse, so perfect tracking reads as roughly 0.7°.",
                 "Detection", true);
        addFloat("trackMotion", "Target motion", 4.0, {1.0, 20.0, 0.5, 1, "°/tick"},
                 "The victim must move across the attacker's view at least this fast for tracking to be judged.",
                 "Detection", true);
    }
};

}  // namespace

std::unique_ptr<Check> makeKillAura() { return std::make_unique<KillAura>(); }

}  // namespace vigil::detection
