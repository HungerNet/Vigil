#pragma once
// Vigil — what the runtime reads of the engine (RUST_PLAN.md P7D, P7D_PLAN.md §3.1): the answers of the
// Rust engine's queries (vigil_rs_engine_query, ABI 7), decoded into plain values. Each is a fresh copy:
// nothing points into Rust. The runtime's logic (src/game: alerts, briefing, highlight, player lookup)
// reads only these; the engine host answers them (host.h).

#include <cstdint>
#include <string>
#include <vector>

namespace vigil::shadow {

// VIGIL_RS_QUERY_STATE.
struct RuntimeState {
    std::uint64_t alertSeq = 0;      // the last alert's sequence (0: none yet)
    std::uint64_t matchCount = 0;    // matches started this session
    double matchStartedMs = -1.0;    // the current (or last) match's start
    double lastTimeMs = 0.0;         // the last frame's time
    bool inMatch = false;            // a match or its post-game
    bool marksReadOnly = false;      // the marks file opened read-only
    std::string marksLoadNote;       // why (the "records:" log line)
};

// One alert of VIGIL_RS_QUERY_ALERTS.
struct RuntimeAlert {
    std::uint64_t seq = 0;
    std::string playerKey, name;
    int check = -1;
    std::string checkName;           // the check's display name ("Check" when out of range)
    float confidence = 0.f;
    std::vector<std::string> reasons;
    bool confirmed = false, watched = false;   // the player's marks now
};

// One session record of VIGIL_RS_QUERY_PLAYERS.
struct RuntimePlayer {
    std::string key, name;
    int entityId = -1;
    bool present = false, local = false, participant = false, inThisGame = false;
    float suspicion = 0.f, peakSuspicion = 0.f;
    int scenesSeen = 0, priorDetections = 0;
    bool watched = false, confirmed = false, exempt = false;
    std::string firstReason;         // the mark's first reason ("" without one)
};

// Decoders of the query records (false: malformed, `out` unspecified).
bool decodeState(const std::string& bytes, RuntimeState& out);
bool decodeAlerts(const std::string& bytes, std::vector<RuntimeAlert>& out);
bool decodePlayers(const std::string& bytes, std::vector<RuntimePlayer>& out);

// Exact equality (floats by bits) and, for a difference report, the first field that differs ("" when
// equal) and a full description.
std::string firstDifference(const RuntimeState& a, const RuntimeState& b);
std::string firstDifference(const std::vector<RuntimeAlert>& a, const std::vector<RuntimeAlert>& b);
std::string firstDifference(const std::vector<RuntimePlayer>& a, const std::vector<RuntimePlayer>& b);
std::string describe(const RuntimeState& s);
std::string describe(const std::vector<RuntimeAlert>& alerts);
std::string describe(const std::vector<RuntimePlayer>& players);

}  // namespace vigil::shadow
