// AutoClicker — machine-regular click timing.
//
// Observers never see clicks, only arm swings relayed by the server. On vanilla-derived servers a
// swing is relayed only once the previous swing passed its halfway point (≈ every 3 ticks), so
// raw CPS above ~6.7 is invisible. Vigil therefore measures the *structure* of swing timing at
// tick resolution, and learns the server's relay floor from the session's data.
//
// Declaration only (RUST_PLAN.md P5): the check runs in the Rust engine,
// rust/crates/vigil-detection/src/checks/autoclicker.rs. This class declares its identity,
// indicators and parameters for the settings registry and the UI.

#include "../check.h"

namespace vigil::detection {
namespace {

class AutoClicker final : public Check {
public:
    AutoClicker()
        : Check("autoclicker", "AutoClicker", CheckCategory::Combat, "Machine-regular click timing",
                "Human clicking drifts across neighboring tick lengths; clicking software repeats one interval "
                "exactly. Vigil looks at the timing between swings in combat, not raw clicks per second, and ignores "
                "intervals at the server's relay limit, where every fast clicker looks the same.") {
        defAlert_ = 75.f;
        defHalfLife_ = 60.f;
        defMinEvidence_ = 3;
    }
    bool supportsTickSampling() const override { return false; }

protected:
    void registerSettings() override {
        addIndicator("consistency", "Timing consistency",
                     "Nearly every swing interval in a long sample is the same number of ticks.", 1.0f);
        addIndicator("streak", "Identical intervals",
                     "A long unbroken run of identical swing intervals.", 1.4f);
        addIndicator("rate", "Rate ceiling", "Sustained swing rate above what human clicking sustains.", 0.8f);

        addInt("sample", "Sample size", 30, {10, 80, 1, 0, "intervals"},
               "Number of swing intervals analyzed together for timing consistency.");
        const ParamId modeShare = addFloat("modeShare", "Consistency limit", 0.92, {0.6, 1.0, 0.01, 2, ""},
                                           "Fraction of intervals sharing the same tick length above which timing is considered robotic.");
        preset(modeShare, 0.96, 0.92, 0.88);
        const ParamId streak = addInt("streak", "Identical run", 20, {6, 60, 1, 0, "intervals"},
                                      "Length of an unbroken run of identical intervals that counts as evidence.");
        preset(streak, 26, 20, 15);
        addFloat("maxCps", "Rate ceiling", 18.0, {8.0, 25.0, 0.5, 1, "swings/s"},
                 "Swings per second, sustained over 40 swings, considered beyond human clicking. Only "
                 "reachable when the server relays every swing.", "Detection", true);
        const ParamId maxInterval = addInt("maxInterval", "Clicking regime", 6, {3, 12, 1, 0, "ticks"},
                                           "Only swing intervals up to this length count as clicking. Slower, rhythmic hits (one per "
                                           "hurt cycle) are combat timing, not clicking, and are ignored.");
        spec(maxInterval).warning = "Long intervals include hit timing; steady combo rhythm can then look machine-regular.";
        spec(maxInterval).warnWhen = [](const ParamView& s) { return s.i() > 8; };
        const ParamId combatOnly = addBool("combatOnly", "Combat clicks only", true,
                                           "Only analyze swings while another player is within 6 blocks.");
        spec(combatOnly).warning = "Swings while mining or idling will be analyzed and can mix unrelated rhythms.";
        spec(combatOnly).warnWhen = [](const ParamView& s) { return !s.b(); };
    }
};

}  // namespace

std::unique_ptr<Check> makeAutoClicker() { return std::make_unique<AutoClicker>(); }

}  // namespace vigil::detection
