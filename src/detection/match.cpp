#include "match.h"

namespace vigil::detection {

const char* gamePhaseName(GamePhase p) {
    switch (p) {
        case GamePhase::Lobby: return "Lobby";
        case GamePhase::Queue: return "Queue";
        case GamePhase::Match: return "Match";
        case GamePhase::PostGame: return "Post-game";
        case GamePhase::Replay: return "Replay";
        default: return "Idle";
    }
}

}  // namespace vigil::detection
