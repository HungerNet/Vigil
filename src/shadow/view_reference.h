#pragma once
// Vigil — the runtime's queries answered from the view (RUST_PLAN.md P7D, P7D_PLAN.md §3.2): exactly what
// the runtime read of the C++ view until the P7D switch, in the query records' shape. The engine host
// compares the Rust engine's answers with these after every call (the checked reference) and answers
// with these when the fallback (diagnostics.viewQueries) is on. Removed at the P7D completion with the
// view.

#include "../detection/engine.h"
#include "engine_queries.h"

#include <cstdint>
#include <vector>

namespace vigil::shadow {

RuntimeState viewState(const detection::Engine& view);
std::vector<RuntimeAlert> viewAlerts(const detection::Engine& view, std::uint64_t after);
std::vector<RuntimePlayer> viewPlayers(const detection::Engine& view);

}  // namespace vigil::shadow
