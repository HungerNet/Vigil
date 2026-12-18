#pragma once
// VigilShadow --runtime: the runtime's decisions as they were made before the P7D switch, reading the
// C++ engine model (the view) — the checked reference the runtime's new data path (the Rust engine's
// queries, src/game/chat_language.h and alerts.h) is proven against (RUST_PLAN P7D, P7D_PLAN.md §4 V2).
//
// The bodies are the pre-switch src/game/chat_language.cpp, alerts.cpp and runtime.cpp code verbatim,
// except that identity::Service is a NickLookup (the offline harness has no identity tools) and the
// output types are the runtime's. Removed with the view at the P7D completion (the frozen outputs,
// tests/fixtures/engine-reference/runtime-outputs.txt, then stand alone).

#include "../../src/detection/engine.h"
#include "../../src/game/chat_language.h"

#include <cstdint>
#include <string>

namespace vigil::shadow::reference {

// The alert's chat line, JSON and legacy, as Runtime::dispatchAlerts built it.
std::string alertJson(const detection::Engine& e, const detection::Alert& a, bool clickToReport);
std::string alertLegacy(const detection::Engine& e, const detection::Alert& a);

// buildBriefing on the model and Runtime::announceMatch's line.
std::string briefingLine(const detection::Engine& e, const game::NickLookup& nicks);

// Runtime::announceMatch's clock on the model.
struct BriefingClock {
    std::uint64_t briefedMatch = 0;
    double dueMs = -1.0;
    bool due(const detection::Engine& e);
};

// Runtime::onRenderEntities' style callback and Runtime::ensureHooks' trigger, on the model.
bool highlightStyle(const detection::Engine& e, int entityId, const game::HighlightSettings& s, const game::HighlightColors& colors,
                    HighlightStyle& out);
// The trigger's player, "<key> <name>" (the runtime logs the name); "" when none.
std::string highlightTrigger(const detection::Engine& e, float threshold, bool confirmedToo);

// Runtime::runCommand's focus lookup ("" when not observed this session).
std::string resolvePlayer(const detection::Engine& e, const std::string& lowerName);

}  // namespace vigil::shadow::reference
