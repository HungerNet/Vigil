#pragma once
// Vigil Utilities — optional Bed Wars helpers restored from the legacy client:
//   Auto Who              sends /who when a game starts
//   Fast Buy              turns Quick Buy clicks into instant purchases
//   Party Detector        batches lobby "has joined"/"has quit" lines into party sizes
//   Party Queue Detector  finds parties from runs of consecutive entity ids when joining a queue
//
// Since the services switch (RUST_PLAN.md P7A) their logic is Rust (rust/crates/vigil-services,
// reached through the clients of src/shadow/services_script.h); the C++ implementation was removed
// at the P7A completion. What stays here is what the UI and the runtime read: the settings, the
// activity log and the live state (UI data, until the UI is ported: P7C), and the result types.

#include <cstdint>
#include <deque>
#include <mutex>
#include <string>
#include <vector>

namespace vigil {
struct Setting;
// The harness compares the activity log with its Rust twin (src/shadow/services_access.h).
struct ServicesAccess;
}

namespace vigil::utilities {

// ── Settings (registered once, shared by the runtime and the UI) ──────────────────────────────
struct UtilitySettings {
    Setting* autoWho = nullptr;
    Setting* autoWhoDelay = nullptr;
    Setting* autoWhoKey = nullptr;
    Setting* fastBuy = nullptr;
    Setting* fastBuyKey = nullptr;
    Setting* partyChat = nullptr;
    Setting* partyChatKey = nullptr;
    Setting* partyQueue = nullptr;
    Setting* partyQueueKey = nullptr;
    Setting* announceInChat = nullptr;
};
void registerSettings();
const UtilitySettings& settings();

// ── Activity log (thread-safe; read by the UI) ────────────────────────────────────────────────
enum class Kind { AutoWho, FastBuy, PartyChat, PartyQueue };
const char* kindName(Kind k);

struct ActivityEntry {
    double timeMs = 0.0;   // wall clock (epoch ms)
    Kind kind = Kind::AutoWho;
    std::string text;
    bool highlight = false;  // a result (party found) rather than routine activity
};

class Activity {
public:
    static Activity& instance();
    void add(Kind kind, std::string text, bool highlight = false);
    std::vector<ActivityEntry> recent(int max) const;              // newest first, all kinds
    std::vector<ActivityEntry> recent(Kind kind, int max) const;   // newest first
    int count(Kind kind) const;
    void clear();

private:
    friend struct ::vigil::ServicesAccess;
    mutable std::mutex mu_;
    std::deque<ActivityEntry> entries_;
    int counts_[4] = {};
};

double epochMs();

// What the runtime currently sees, for contextual status on the Utilities page.
struct LiveState {
    bool hosted = false;          // running in the game (false in the preview)
    bool hypixel = false;
    bool chatReader = false;      // chat lines can be read
    bool bedwarsPregame = false;  // in a Bed Wars pre-game lobby
    std::string mode;             // "Doubles", "4v4v4v4", …
    int queueMaxParty = 0;
    bool quickBuyOpen = false;
};
void setLiveState(const LiveState& s);
LiveState liveState();

// ── Results the utilities return (the Rust services' answers, read by the clients) ─────────────
struct PartyAnnouncement {
    bool joined = true;        // false = quit
    int size = 0;
    std::vector<std::string> names;
};

struct QueueParty {
    int size = 0;
    int minId = 0;
    int maxId = 0;
};

struct QueueResult {
    std::vector<QueueParty> parties;
    bool requeueSuggested = false;   // every recent id was low: a brand new server
};

}  // namespace vigil::utilities
