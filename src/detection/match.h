#pragma once
// Vigil detection framework — game phases and scenes.
//
// The scoreboard tells Vigil whether it is in a lobby, a pre-game queue, a match or a replay. It
// cannot see the end of a match (the scoreboard is unchanged after a win), and nothing marks the
// start of one. The match tracker adds both (the Rust engine's, matchtracker.rs):
//
//   phase   Idle · Lobby · Queue · Match · Post-game · Replay
//   scene   a counter that advances on every world change and every match start. Players are
//           "in this game" when they were seen in the current scene.
//
// This is its state as the view receives it (src/shadow/view.cpp): the UI reads the phase, the
// scene and the match times.

#include "types.h"

#include <cstdint>

namespace vigil::detection {

// Host access to the internals (src/shadow/view.h): the view of the Rust engine sets this object's
// state directly.
struct EngineAccess;

enum class GamePhase : std::uint8_t { Idle, Lobby, Queue, Match, PostGame, Replay };

const char* gamePhaseName(GamePhase p);

class MatchTracker {
public:
    GamePhase phase() const { return phase_; }
    int scene() const { return scene_; }
    int matchScene() const { return matchScene_; }       // scene of the current or last match (-1 = none)
    // Scene of the queue that turned into the current match in the same world (-1 = none). The
    // queue and its match are the same game for relevance and confidence.
    int queueScene() const { return queueScene_; }
    double matchStartedMs() const { return matchStartedMs_; }
    double matchEndedMs() const { return matchEndedMs_; }
    std::uint64_t matchCount() const { return matches_; }
    bool inMatch() const { return phase_ == GamePhase::Match || phase_ == GamePhase::PostGame; }

private:
    friend struct EngineAccess;

    GamePhase phase_ = GamePhase::Idle;
    GamePhase lastSolid_ = GamePhase::Idle;   // last phase other than Idle (scoreboard flicker)
    bool postGame_ = false;
    bool endReported_ = true;     // the current match's end was already reported
    bool pendingSceneChange_ = false;
    int scene_ = 0;
    int matchScene_ = -1;
    int queueScene_ = -1;
    double matchStartedMs_ = -1.0;
    double matchEndedMs_ = -1.0;
    std::uint64_t matches_ = 0;
};

}  // namespace vigil::detection
