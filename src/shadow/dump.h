#pragma once
// Vigil shadow mode — the full engine state as text (the VigilParity format, P1_PLAN.md §3).
//
// Moved here from tools/parity/parity.cpp in P4 (unchanged, byte for byte) so that the DLL can write
// both engines' full state when shadow mode finds a difference (P4_PLAN.md §3.4). VigilParity and
// the Rust twin (vigil-detection/src/parity.rs `dump_engine`) produce the same text for engines in
// the same state.

#include "../detection/engine.h"

#include <string>

namespace vigil::shadow {

// Every evidence item with its values and envelope, contributions and confidence, detections,
// timelines, confidence histories, behavior statistics, alerts, debug lines, combat events and
// player states. Lines are cut at 4095 bytes, as vsnprintf into a 4096-byte buffer.
std::string engineDump(const detection::Engine& e);

}  // namespace vigil::shadow
