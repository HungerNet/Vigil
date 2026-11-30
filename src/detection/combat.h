#pragma once
// Vigil detection framework — attributed melee hits.
//
// The client never sees "player A attacked player B". It sees B's hurt animation start and the
// arm swings of nearby players; the Rust engine's resolver (combat.rs) attributes each hurt to the
// swinging player whose aim best explains it. The last 64 events are part of the engine's state
// (Status, the Evidence Explorer), as the view receives them.

#include "types.h"

#include <cstdint>
#include <vector>

namespace vigil::detection {

struct CombatEvent {
    std::uint64_t id = 0;
    Tick tick = 0;            // tick the victim's hurt animation started
    double timeMs = 0.0;
    int attacker = -1;        // entity ids
    int victim = -1;
    int candidates = 0;       // swinging players that could explain the hit
    float certainty = 0.f;    // 0..1
    double reach = 0.0;       // latency-compensated eye→hitbox distance (minimum over window)
    double reachRaw = 0.0;    // same-tick distance, uncompensated
    double aimOutside = 0.0;  // degrees between look direction and victim hitbox (min over window)
    double yawError = 0.0;    // |yaw to victim center − attacker yaw| at the hit tick
    float attackerYaw = 0.f;
    float attackerPitch = 0.f;
    Vec3 attackerEye;
    Vec3 victimPos;
    Vec3 knockbackDir;        // horizontal unit vector attacker → victim
    bool victimOnGround = false;
    bool attackerSprinting = false;
    int attackerItem = -1;
};

}  // namespace vigil::detection
