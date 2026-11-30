// BHop — airborne-segment physics.
//
// Each complete jump (takeoff → landing) is compared with the vanilla jump arc and vanilla air
// control. Data quality matters more here than anywhere: positions arrive every ~2 ticks and in
// bursts, so velocities are measured over 4-tick, update-aware spans, jumps with a lag gap are not
// judged, and a mid-air wall collision (one velocity axis stopping dead) is not read as a turn.
//
// Declaration only (RUST_PLAN.md P5): the check runs in the Rust engine,
// rust/crates/vigil-detection/src/checks/bhop.rs. This class declares its identity,
// indicators and parameters for the settings registry and the UI.

#include "../check.h"

namespace vigil::detection {
namespace {

class BHop final : public Check {
public:
    BHop()
        : Check("bhop", "BHop", CheckCategory::Movement, "Jump physics that vanilla cannot produce",
                "A vanilla jump on flat ground stays airborne for about 12 ticks, and in the air a player can add only "
                "0.026 blocks per tick while momentum decays by 9% per tick. Vigil flags low hops, hop chains faster "
                "than vanilla, and mid-air turns or acceleration beyond air control. Jumps under ceilings (anywhere "
                "over the hitbox), with Jump Boost, after knockback, into walls or with lag gaps are skipped.") {
        defAlert_ = 70.f;
        defHalfLife_ = 30.f;
        defMinEvidence_ = 3;
    }
    bool supportsTickSampling() const override { return false; }
    std::vector<std::string> requirements() const override { return {"Server positions", "Ground state", "Surface blocks"}; }

protected:
    void registerSettings() override {
        addIndicator("short_air", "Short air time",
                     "A jump on flat ground landed several ticks earlier than the vanilla arc allows.", 1.2f);
        addIndicator("hop_speed", "Hop speed", "A chain of hops faster than vanilla sprint-jumping.", 1.0f);
        addIndicator("air_strafe", "Air strafe",
                     "Mid-air change of direction beyond vanilla air control while keeping speed.", 1.3f);
        addIndicator("air_accel", "Air acceleration", "Speed gained in the air beyond vanilla air control.", 1.0f);

        const ParamId maxAir = addInt("maxAirTicks", "Short hop limit", 8, {5, 11, 1, 0, "ticks"},
                                      "Flat-ground jumps that land within this many ticks count as low hops. Vanilla is 12 ticks; "
                                      "packet timing can shorten an observed jump by up to two.");
        preset(maxAir, 7, 8, 9);
        const ParamId hopLimit = addFloat("hopLimit", "Hop speed limit", 0.40, {0.36, 0.7, 0.005, 3, "b/tick"},
                                          "Average speed across three or more consecutive hops above which the chain counts as "
                                          "evidence. Scaled by Speed potions.");
        preset(hopLimit, 0.43, 0.40, 0.385);
        const ParamId tolerance = addFloat("airTolerance", "Air control tolerance", 0.06, {0.02, 0.2, 0.005, 3, "b/tick"},
                                           "Extra velocity change allowed in the air on top of vanilla air control, covering the "
                                           "1/32-block precision of position packets.", "Detection", true);
        spec(tolerance).warning = "Low tolerance lets position-packet rounding look like air control.";
        spec(tolerance).warnWhen = [](const ParamView& s) { return s.value < 0.04; };
    }
};

}  // namespace

std::unique_ptr<Check> makeBHop() { return std::make_unique<BHop>(); }

}  // namespace vigil::detection
