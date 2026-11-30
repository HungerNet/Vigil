#include "roster.h"

#include <cctype>

namespace vigil::detection {

const char* entityKindName(EntityKind k) {
    switch (k) {
        case EntityKind::Npc: return "NPC";
        case EntityKind::Duplicate: return "Duplicate";
        default: return "Player";
    }
}

int uuidVersionOf(const std::string& uuid) {
    std::string hex;
    for (char c : uuid) {
        if (c == '-') continue;
        if (!std::isxdigit(static_cast<unsigned char>(c))) return 0;
        hex.push_back(c);
    }
    if (hex.size() != 32) return 0;
    const char v = hex[12];
    return std::isdigit(static_cast<unsigned char>(v)) ? v - '0' : 0;
}

bool isValidPlayerName(const std::string& name) {
    if (name.empty() || name.size() > 16) return false;
    for (char c : name) {
        if (!(std::isalnum(static_cast<unsigned char>(c)) || c == '_')) return false;
    }
    return true;
}

}  // namespace vigil::detection
