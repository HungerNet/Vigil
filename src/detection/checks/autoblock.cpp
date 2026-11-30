// AutoBlock — attacking while continuously blocking. Ported from the original check; now counts
// genuine swing *starts* (the original counted every animation tick of an existing swing).
//
// Declaration only (RUST_PLAN.md P5): the check runs in the Rust engine,
// rust/crates/vigil-detection/src/checks/autoblock.rs. This class declares its identity,
// indicators and parameters for the settings registry and the UI.

#include "../check.h"

namespace vigil::detection {
namespace {

class AutoBlock final : public Check {
public:
    AutoBlock()
        : Check("autoblock", "AutoBlock", CheckCategory::Combat, "Attacking while holding a sword block",
                "In vanilla 1.8 a player cannot swing while their sword is raised: clicks are consumed until the block "
                "is released. Vigil counts new swings that begin while the player has been blocking continuously for "
                "several ticks and is still blocking afterwards.") {
        defAlert_ = 70.f;
        defHalfLife_ = 40.f;
        defMinEvidence_ = 4;
    }

protected:
    void registerSettings() override {
        addIndicator("swing_block", "Swing while blocking", "A swing began during a continuous block.", 1.0f);
        const ParamId minBlock = addInt("minBlockTicks", "Block duration", 3, {1, 10, 1, 0, "ticks"},
                                        "How long the block must have been held before a swing counts. Fast legitimate block-hitting "
                                        "releases and re-raises the sword between swings.");
        preset(minBlock, 4, 3, 2);
    }
};

}  // namespace

std::unique_ptr<Check> makeAutoBlock() { return std::make_unique<AutoBlock>(); }

}  // namespace vigil::detection
