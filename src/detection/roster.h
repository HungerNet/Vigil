#pragma once
// Vigil detection framework — who counts as a player.
//
// `world.playerEntities` holds every EntityPlayer: real players, Hypixel NPCs, Watchdog bots and
// replay copies. The Rust engine classifies them (roster.rs; PLAN.md §6.6); what remains here is the
// kind the view reports for each filtered entity and the name and UUID rules the marks store uses.

#include "types.h"

#include <string>

namespace vigil::detection {

enum class EntityKind : std::uint8_t { Player, Npc, Duplicate };

const char* entityKindName(EntityKind k);

// Version nibble of a textual UUID (dashed or not); 0 when malformed.
int uuidVersionOf(const std::string& uuid);
// 1–16 characters of [A-Za-z0-9_].
bool isValidPlayerName(const std::string& name);

}  // namespace vigil::detection
