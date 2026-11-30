// Speed — horizontal movement faster than the vanilla envelope.
//
// Measurement. Speeds are taken between the ticks positions were *received* (see
// PlayerTrack::horizontal_speed_fresh, track.rs), so a lag catch-up is spread over the time it really covers
// instead of being squeezed into the window. Evidence strength is scaled by how regular the
// position updates were.
//
// Limits scale with the largest movement multiplier seen over the window (movement attribute,
// Speed effects, conservative allowance when effect data is stale), so a potion that just ended
// still explains the movement it produced. Movement states that legitimately exceed the flat-ground
// envelope are exempt or tolerated:
//   * knockback, teleports, riding, liquids, ladders, cobwebs, flight, server stalls (shared)
//   * ice and slime                                                   (momentum surfaces)
//   * head-hitter jumping under a two-block ceiling                   (short, fast jumps)
//   * repeated step-up jumps on stairs, slabs and climbs              (shorter air time)
//
// Declaration only (RUST_PLAN.md P5): the check runs in the Rust engine,
// rust/crates/vigil-detection/src/checks/speed.rs. This class declares its identity,
// indicators and parameters for the settings registry and the UI.

#include "../check.h"

namespace vigil::detection {
namespace {

class Speed final : public Check {
public:
    Speed()
        : Check("speed", "Speed", CheckCategory::Movement, "Movement faster than vanilla allows",
                "Compares horizontal speed with the vanilla envelope: about 0.28 blocks per tick sprinting on the "
                "ground and 0.36 sprint-jumping, scaled by the player's movement-speed attribute and Speed effects. "
                "Speeds are measured between received positions, so lag catch-ups don't count. Knockback, "
                "teleports, ice, slime, liquids, ladders, cobwebs, riding, flight, low ceilings and server lag are "
                "skipped; stairs and slabs are tolerated.") {
        defAlert_ = 72.f;
        defHalfLife_ = 25.f;
        defMinEvidence_ = 3;
    }
    std::vector<std::string> requirements() const override {
        return {"Server positions", "Movement attribute or potion effects", "Surface blocks"};
    }

protected:
    void registerSettings() override {
        addIndicator("sustained", "Sustained speed",
                     "Average speed over one second exceeds the sprint-jump envelope.", 1.0f);
        addIndicator("ground", "Ground speed", "Speed while staying on the ground exceeds sprinting.", 1.2f);
        addIndicator("burst", "Burst", "A short movement far beyond any vanilla speed without a teleport.", 0.6f);

        const ParamId airLimit = addFloat("limit", "Sprint-jump limit", 0.40, {0.36, 0.7, 0.005, 3, "b/tick"},
                                          "One-second average speed above which movement counts as evidence. Vanilla sprint-jumping "
                                          "averages 0.356 b/tick. Movement modifiers raise this limit automatically.");
        preset(airLimit, 0.43, 0.40, 0.385);
        const ParamId groundLimit = addFloat("groundLimit", "Ground limit", 0.31, {0.28, 0.6, 0.005, 3, "b/tick"},
                                             "Average speed while on the ground above which movement counts as evidence. Vanilla "
                                             "sprinting is 0.281 b/tick.");
        preset(groundLimit, 0.33, 0.31, 0.30);
        addFloat("burst", "Burst limit", 1.0, {0.6, 3.0, 0.05, 2, "b/tick"},
                 "Four-tick average speed treated as a burst. Movement above 4 b/tick is treated as a "
                 "teleport and ignored.", "Detection", true);
    }
};

}  // namespace

std::unique_ptr<Check> makeSpeed() { return std::make_unique<Speed>(); }

}  // namespace vigil::detection
