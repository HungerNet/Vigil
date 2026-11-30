#pragma once
// Vigil — the view of the Rust engine (RUST_PLAN.md P5, P5_PLAN.md §3.2).
//
// The UI (C++ until RUST_PLAN P7) reads a detection::Engine that never computes — the view —
// holding the Rust engine's state. After every Rust call the host asks the Rust engine for an
// update (vigil_rs_engine_view, written by vigil-detection/src/view.rs) and applies it here. Only
// what changed crosses; every delta is exact by construction (view.rs), and the host checks the
// result with the shadow digests anyway (view vs Rust, after every call).
//
// EngineAccess is the one door into the engine model's internals: Engine, Session, MatchTracker,
// Marks and ConfidenceModel declare it a friend. Pure C++ (std + vigil_detection), like the
// digests: vigil_shadow_core.

#include "../detection/engine.h"

#include <cstddef>
#include <cstdint>
#include <string>

namespace vigil::detection {

struct EngineAccess {
    // Applies one view update to `view` (an initialized model). False, with the reason in `error`,
    // for a malformed or inconsistent update; the view may then be partly updated, and the host
    // asks for a full update, which starts from nothing.
    static bool applyView(Engine& view, const std::uint8_t* data, std::size_t size, std::string& error);

    // The marks as vigil-detection view::decode_marks reads them (every field, in key order): what
    // the host sends the Rust engine after the user edited marks in the UI.
    static std::string encodeMarks(const Marks& marks);

    // Makes `marks` the writer of its file without loading it (Marks::setPath would load and
    // replace what it holds): the host does this when no Rust engine is left to save the user's
    // edits (host.h, the Stopped state).
    static void setMarksPath(Marks& marks, const std::string& path);

    // A confidence model's displayed state (its value and last detection, the P4 pulse fields).
    static void setModel(ConfidenceModel& m, float value, double lastDetectionMs);

    // What the digests do not compare, folded: the match tracker's private state and timing, the
    // session's start, the marks' read-only state and note, the stall window. Offline harnesses
    // fold it after every frame into the per-session reference (tools/shadow, P5 completion).
    static std::uint64_t extrasDigest(const Engine& e);
};

}  // namespace vigil::detection

namespace vigil::shadow {

// The view format (vigil-detection view::FORMAT).
constexpr std::uint32_t kViewFormat = 1;

}  // namespace vigil::shadow
