#pragma once
// Vigil — the view of the Rust engine (RUST_PLAN.md P5, P5_PLAN.md §3.2).
//
// When the Rust engine drives Vigil, the UI (C++ until RUST_PLAN P7) reads a detection::Engine that
// never computes — the view — holding the Rust engine's state. After every Rust call the host asks
// the Rust engine for an update (vigil_rs_engine_view, written by vigil-detection/src/view.rs) and
// applies it here. Only what changed crosses; every delta is exact by construction (view.rs), and
// the host checks the result with the P4 digests anyway (view vs Rust, after every call).
//
// EngineAccess is the one door into an engine's internals: Engine, Session, MatchTracker, Marks and
// ConfidenceModel declare it a friend. It is used by the view, by the standby's marks, and by the
// failover (an engine that already holds the session gets its file paths without loading them).
// Pure C++ (std + vigil_detection), like the digests: vigil_shadow_core.

#include "../detection/engine.h"

#include <cstddef>
#include <cstdint>
#include <string>

namespace vigil::detection {

struct EngineAccess {
    // Applies one view update to `view` (an initialized engine whose onFrame is never called).
    // False, with the reason in `error`, for a malformed or inconsistent update; the view may then
    // be partly updated, and the host asks for a full update, which starts from nothing.
    static bool applyView(Engine& view, const std::uint8_t* data, std::size_t size, std::string& error);

    // The marks as vigil-detection view::decode_marks reads them (every field, in key order): what
    // the host sends the Rust engine after the user edited marks in the UI.
    static std::string encodeMarks(const Marks& marks);

    // Every mark and the read-only state of `from`; `to` keeps its own path (the standby has none)
    // and gets a new revision.
    static void copyMarks(const Marks& from, Marks& to);

    // Failover (P5_PLAN.md §3.7): the files of an engine that already holds this session, set
    // without loading anything (setHistoryPath / setMarksPath would load and lose the session), and
    // the session's wall-clock start of the engine it replaces (which names the journal file).
    static void setFiles(Engine& e, const std::string& historyPath, const std::string& marksPath,
                         const std::string& journalDirectory, std::uint64_t sessionEpochMs);

    // A confidence model's displayed state (its value and last detection, the P4 pulse fields). A
    // view never evaluates its models, so their decay clock and gate window stay empty.
    static void setModel(ConfidenceModel& m, float value, double lastDetectionMs);

    // What the digests do not compare: the match tracker's private state and timing, the session's
    // start, the marks' read-only state and note, and (with `tickCost`) the wall-clock tick cost.
    // Empty when equal, else the first field that differs (offline harnesses, view vs standby).
    static std::string extrasDifference(const Engine& a, const Engine& b, bool tickCost);
};

}  // namespace vigil::detection

namespace vigil::shadow {

// The view format (vigil-detection view::FORMAT).
constexpr std::uint32_t kViewFormat = 1;

}  // namespace vigil::shadow
