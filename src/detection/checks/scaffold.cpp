// Scaffold family — ported from the original Keep-Y, FlatScaff and LegitScaff checks.
//
// The originals counted every tick of the arm-swing animation as a block placement, which
// inflated "placements" roughly fivefold; their thresholds were tuned against that error. These
// ports count real swing starts (each right-click placement swings once) and are re-tuned.
//
// Declaration only (RUST_PLAN.md P5): the check runs in the Rust engine,
// rust/crates/vigil-detection/src/checks/scaffold.rs. This class declares its identity,
// indicators and parameters for the settings registry and the UI.

#include "../check.h"

namespace vigil::detection {
namespace {

class KeepY final : public Check {
public:
    KeepY()
        : Check("keepy", "Scaffold (Keep-Y)", CheckCategory::World, "Bridging while jumping without gaining height",
                "Watches jumps taken while looking down with blocks in hand. Placing several blocks during one jump "
                "and landing back at the starting height, at sprinting speed, is the signature of scaffolds that "
                "keep the player's Y level fixed. Legitimate jump-bridging is slower; the speed requirement and the "
                "evidence gate separate the two.") {
        defAlert_ = 72.f;
        defHalfLife_ = 30.f;
        defMinEvidence_ = 4;
    }
    bool supportsTickSampling() const override { return false; }

protected:
    void registerSettings() override {
        addIndicator("flat_jump", "Flat jump bridge", "Several placements in one jump that landed at the takeoff height.", 1.0f);
        addFloat("pitch", "Look-down angle", 55.0, {30.0, 90.0, 1.0, 0, "°"},
                 "Minimum pitch (looking down) for a jump to be considered a bridging jump.");
        const ParamId placed = addInt("placements", "Placements per jump", 3, {2, 8, 1, 0, "blocks"},
                                      "Blocks that must be placed during one jump.");
        preset(placed, 4, 3, 2);
        addFloat("minSpeed", "Minimum speed", 0.24, {0.1, 0.5, 0.01, 2, "b/tick"},
                 "Average horizontal speed during the jump. Separates scaffolds from legitimate jump-bridging.");
        addFloat("maxGain", "Height tolerance", 0.3, {0.05, 1.0, 0.05, 2, "blocks"},
                 "Maximum height difference between takeoff and landing.", "Detection", true);
    }
};

class FlatScaffold final : public Check {
public:
    FlatScaffold()
        : Check("flatscaff", "Scaffold (Flat)", CheckCategory::World, "Fast bridging without sneaking or jumping",
                "Looks for players placing blocks under themselves while looking steeply down, without sneaking or "
                "jumping, at a speed only reachable while sprinting forward. Legitimate bridging is done backwards, "
                "which caps speed at walking pace.") {
        defAlert_ = 72.f;
        defHalfLife_ = 30.f;
        defMinEvidence_ = 3;
    }

protected:
    void registerSettings() override {
        addIndicator("fast_bridge", "Fast flat bridge", "Placing blocks underfoot faster than backward walking allows.", 1.0f);
        addFloat("pitch", "Look-down angle", 65.0, {40.0, 90.0, 1.0, 0, "°"},
                 "Minimum pitch while bridging.");
        const ParamId speed = addFloat("minSpeed", "Speed limit", 0.25, {0.15, 0.5, 0.005, 3, "b/tick"},
                                       "Average speed above which flat bridging counts. Walking backwards tops out at 0.216 b/tick.");
        preset(speed, 0.27, 0.25, 0.235);
        addInt("placements", "Placements", 3, {2, 10, 1, 0, "blocks"},
               "Blocks placed within one second.");
    }
};

class LegitScaff final : public Check {
public:
    LegitScaff()
        : Check("legitscaff", "LegitScaff", CheckCategory::World, "Automated edge sneaking while bridging (eagle)",
                "Edge-sneaking scaffolds tap sneak for a tick or two exactly at each block edge. Vigil records the "
                "sneak taps a bridging player makes next to block placements and looks for taps that are both "
                "minimal in duration and metronome-regular, which skilled humans approach but do not sustain.") {
        defAlert_ = 75.f;
        defHalfLife_ = 40.f;
        defMinEvidence_ = 3;
    }
    bool supportsTickSampling() const override { return false; }

protected:
    void registerSettings() override {
        addIndicator("edge_taps", "Edge-perfect taps", "Minimal, perfectly regular sneak taps at each placement.", 1.0f);
        const ParamId taps = addInt("taps", "Taps analyzed", 6, {4, 20, 1, 0, "taps"}, "Consecutive taps analyzed together.");
        preset(taps, 8, 6, 5);
        addInt("maxTapTicks", "Tap duration", 2, {1, 5, 1, 0, "ticks"},
               "Sneak taps no longer than this are considered minimal.");
        addFloat("maxCv", "Regularity limit", 0.10, {0.02, 0.4, 0.01, 2, ""},
                 "Coefficient of variation of the interval between taps below which tapping is considered "
                 "machine-regular.", "Detection", true);
        addFloat("pitch", "Look-down angle", 70.0, {40.0, 90.0, 1.0, 0, "°"}, "Minimum pitch while bridging.",
                 "Detection", true);
    }
};

}  // namespace

std::unique_ptr<Check> makeKeepY() { return std::make_unique<KeepY>(); }
std::unique_ptr<Check> makeFlatScaffold() { return std::make_unique<FlatScaffold>(); }
std::unique_ptr<Check> makeLegitScaff() { return std::make_unique<LegitScaff>(); }

}  // namespace vigil::detection
