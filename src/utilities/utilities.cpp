#include "utilities.h"

#include "../core/settings.h"

#include <chrono>

namespace vigil::utilities {

// ── Settings ─────────────────────────────────────────────────────────────────────────────────

namespace {
UtilitySettings g_settings;
}

void registerSettings() {
    if (g_settings.autoWho) return;
    auto& S = Settings::instance();
    auto grp = [](Setting& s, bool adv = false) -> Setting& { s.group = "Utilities"; s.advanced = adv; return s; };
    g_settings.autoWho = &grp(S.addBool("utilities.autoWho", "Auto Who", false,
                                        "Sends /who as soon as a game starts so you see everyone in the lobby."));
    g_settings.autoWhoDelay = &grp(S.addInt("utilities.autoWho.delay", "Delay", 400, {0, 3000, 50, 0, "ms"},
                                            "Wait this long after the game-start message before sending /who."), true);
    g_settings.autoWhoKey = &grp(S.addKey("utilities.autoWho.key", "Toggle Auto Who", 0,
                                          "Keyboard shortcut that turns Auto Who on or off."), true);
    g_settings.fastBuy = &grp(S.addBool("utilities.fastBuy", "Fast Buy", false,
                                        "In the Bed Wars Quick Buy menu, a left click buys instantly (it is sent as the "
                                        "shop's middle-click purchase)."));
    g_settings.fastBuyKey = &grp(S.addKey("utilities.fastBuy.key", "Toggle Fast Buy", 0,
                                          "Keyboard shortcut that turns Fast Buy on or off."), true);
    g_settings.partyChat = &grp(S.addBool("utilities.partyChat", "Party Detector", false,
                                          "In Bed Wars pre-game lobbies, groups the \"has joined\" and \"has quit\" lines "
                                          "that arrive together and reports the party size."));
    g_settings.partyChatKey = &grp(S.addKey("utilities.partyChat.key", "Toggle Party Detector", 0,
                                            "Keyboard shortcut that turns the Party Detector on or off."), true);
    g_settings.partyQueue = &grp(S.addBool("utilities.partyQueue", "Party Queue Detector", false,
                                           "When you join a Bed Wars queue on a busy server, finds parties from players "
                                           "that were spawned with consecutive entity ids."));
    g_settings.partyQueueKey = &grp(S.addKey("utilities.partyQueue.key", "Toggle Party Queue Detector", 0,
                                             "Keyboard shortcut that turns the Party Queue Detector on or off."), true);
    g_settings.announceInChat = &grp(S.addBool("utilities.announce", "Announce in chat", true,
                                               "Print utility results (parties found, /who sent) as a Vigil chat line. "
                                               "Results always appear on the Utilities page."));
}

const UtilitySettings& settings() { return g_settings; }

// ── Activity ─────────────────────────────────────────────────────────────────────────────────

const char* kindName(Kind k) {
    switch (k) {
        case Kind::AutoWho: return "Auto Who";
        case Kind::FastBuy: return "Fast Buy";
        case Kind::PartyChat: return "Party Detector";
        case Kind::PartyQueue: return "Party Queue Detector";
    }
    return "";
}

double epochMs() {
    using namespace std::chrono;
    return static_cast<double>(duration_cast<milliseconds>(system_clock::now().time_since_epoch()).count());
}

namespace {
std::mutex g_liveMu;
LiveState g_live;
}  // namespace

void setLiveState(const LiveState& s) {
    std::lock_guard<std::mutex> lk(g_liveMu);
    g_live = s;
}

LiveState liveState() {
    std::lock_guard<std::mutex> lk(g_liveMu);
    return g_live;
}

Activity& Activity::instance() {
    static Activity a;
    return a;
}

void Activity::add(Kind kind, std::string text, bool highlight) {
    std::lock_guard<std::mutex> lk(mu_);
    entries_.push_front({epochMs(), kind, std::move(text), highlight});
    while (entries_.size() > 200) entries_.pop_back();
    ++counts_[static_cast<int>(kind)];
}

std::vector<ActivityEntry> Activity::recent(int max) const {
    std::lock_guard<std::mutex> lk(mu_);
    std::vector<ActivityEntry> out;
    for (const auto& e : entries_) {
        if (static_cast<int>(out.size()) >= max) break;
        out.push_back(e);
    }
    return out;
}

std::vector<ActivityEntry> Activity::recent(Kind kind, int max) const {
    std::lock_guard<std::mutex> lk(mu_);
    std::vector<ActivityEntry> out;
    for (const auto& e : entries_) {
        if (static_cast<int>(out.size()) >= max) break;
        if (e.kind == kind) out.push_back(e);
    }
    return out;
}

int Activity::count(Kind kind) const {
    std::lock_guard<std::mutex> lk(mu_);
    return counts_[static_cast<int>(kind)];
}

void Activity::clear() {
    std::lock_guard<std::mutex> lk(mu_);
    entries_.clear();
    for (int& c : counts_) c = 0;
}

}  // namespace vigil::utilities
