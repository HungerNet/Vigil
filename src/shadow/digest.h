#pragma once
// Vigil shadow mode — binary state digests (P4_PLAN.md §3.4).
//
// The twin of rust/crates/vigil-detection/src/digest.rs: the same fields, in the same order, hashed
// the same way. The VigilParity dump (dump.h) is the exact description of an engine's state but is
// text and grows to megabytes in a long session; inside the game the C++ and Rust engines are
// compared with these digests instead, after every frame:
//
//   pulse   everything in the dump that is not an unbounded list (engine, statistics, match and
//           session lines, list sizes and last ids; per record its identity, state, statistics and
//           every check line)
//   sweep   one slot at a time: slot 0 the global lists (filtered entities, combat events, alerts,
//           debug lines), slot i record i-1 in full (lists, confidence histories, evidence with
//           values and envelopes, detections, timeline, and the history fields prior*)
//   marks   the user's marks in key order, without their wall-clock times
//   config  the bits of every configuration value
//
// Encoding: integers as int64 words, floating point as the bits of the value as a double (float
// promoted exactly), booleans as 0/1 words, strings as their length and then byte by byte. Every
// step h <- mix((h ^ x) * P), mix(h) = h ^ (h >> 32), is a bijection of the state, so two inputs that
// differ in exactly one field always give different digests.
//
// Pure C++ over the engine's public reads: no globals, no Windows, nothing the engine calls.

#include "../detection/engine.h"

#include <cstdint>

namespace vigil::shadow {

enum DigestKind : std::uint32_t {
    kDigestPulse = 1,
    kDigestSweepSlots = 2,
    kDigestSweep = 3,
    kDigestMarks = 4,
    kDigestConfig = 5,
};

std::uint64_t pulseDigest(const detection::Engine& e);
std::uint64_t sweepSlots(const detection::Engine& e);
std::uint64_t sweepDigest(const detection::Engine& e, std::uint64_t slot);
std::uint64_t marksDigest(const detection::Marks& m);
std::uint64_t configDigest(const detection::EngineConfig& c);

}  // namespace vigil::shadow
