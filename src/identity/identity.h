#pragma once
// Vigil identity tools — denickers, restored from the legacy client and integrated into
// investigations.
//
//   Nick detection     Hypixel gives nicked players version-1 UUIDs (real accounts use version 4).
//   Skin denicker      The signed `textures` property names the account that owns the skin. When a
//                      nicked player keeps their own skin, that account is the player. Hypixel's
//                      pool of nick skins is embedded (nick_skins.inc), so pool skins are recognised
//                      and never looked up. The owner's current name comes from Mojang's public
//                      session server (one request per nicked player).
//   Number denicker    Bed Wars announces lifetime counters ("final #23,835", "bed #21,362"). With
//                      the user's own Bordic API key, each counter maps to candidate accounts;
//                      intersecting finals and beds narrows the candidates.
//
// Privacy: no analytics, telemetry or reporting. Requests are made only for nicked players, only
// to the endpoints above, from a worker thread, with a generic user agent. Each lookup is shown in
// the player's Identity tab. Everything can be switched off in Utilities → Identity tools.
//
// Since the services switch (RUST_PLAN.md P7A) the identity service is Rust (the threaded service
// of rust/crates/vigil-services, driven by src/shadow/services_driver.h with this process's HTTPS
// transport); the C++ service was removed at the P7A completion. What stays is what the UI reads:
// identity::Service::instance() is a *façade* holding a view of the Rust state — applied after every
// section the Rust service runs and checked against it — whose changing calls go to the driver.

#include <atomic>
#include <cstdint>
#include <functional>
#include <map>
#include <mutex>
#include <string>
#include <vector>

namespace vigil {
struct Setting;
// The driver applies and checks the view through it (src/shadow/services_access.h).
struct ServicesAccess;
}

namespace vigil::identity {

// ── UI helpers (pure; checked against tests/fixtures/services/parsers.txt) ─────────────────────
int uuidVersion(const std::string& uuid);                 // 0 when malformed
std::string normalizeUuid(const std::string& any);        // dashed lower-case, empty when invalid

// ── State (as the Rust service holds it; the view decodes it) ─────────────────────────────────
struct Textures {
    std::string skinUrl;
    std::string skinHash;      // last path segment of the skin URL
    std::string profileId;     // owner of the skin (dashed uuid)
    std::string profileName;   // owner's name when the texture was signed
};

enum class SkinKind { Unknown, Own, NickPool, Foreign };
enum class Lookup { Idle, Pending, Done, Failed, Disabled };
const char* lookupName(Lookup l);

struct Profile {
    std::string key;            // engine PlayerRecord key (uuid)
    std::string name;           // name shown in game (the nick, when nicked)
    std::string uuid;
    int uuidVersion = 0;
    bool nicked = false;

    Textures textures;
    SkinKind skin = SkinKind::Unknown;

    // Skin denicker.
    Lookup skinLookup = Lookup::Idle;
    std::string realName;       // current name of the skin's owner
    std::string realUuid;
    std::string skinNote;       // explanation shown in the UI

    // Number denicker.
    Lookup numberLookup = Lookup::Idle;
    std::string finalsNumber, bedsNumber;
    bool finalsChecked = false, bedsChecked = false;   // lookups completed
    std::vector<std::string> candidates;
    std::string numberNote;

    double updatedMs = 0.0;     // epoch ms
};

struct ServiceStats {
    int requests = 0;
    int failures = 0;
    int pending = 0;
    std::string lastError;
    double lastRequestMs = 0.0;
};

struct IdentitySettings {
    Setting* skinDenick = nullptr;
    Setting* autoLookup = nullptr;
    Setting* numberDenick = nullptr;
    Setting* bordicKey = nullptr;
    Setting* announce = nullptr;
};
void registerSettings();
const IdentitySettings& settings();

// The identity settings, as one locked section of the service reads them (an unregistered setting
// reads as off / empty). The Rust service asks for them at the start of each section (a host callback).
struct Config {
    bool skinDenick = false;
    bool autoLookup = false;
    bool numberDenick = false;
    bool announce = false;
    std::string bordicKey;
};
Config currentConfig();

// Performs one HTTPS GET for the Rust service (the host's transport). Returns false on transport failure.
using Fetch = std::function<bool(const std::string& url, int& status, std::string& body, std::string& error)>;

// Who decides (RUST_PLAN.md P7A): the façade's changing calls go to the driver (the Rust identity
// service, src/shadow/services_driver.h). Without one they do nothing.
class Driver {
public:
    virtual ~Driver() = default;
    virtual void observe(const std::string& key, const std::string& name, const std::string& uuid, const std::string& texturesBase64) = 0;
    virtual void requestSkinLookup(const std::string& key) = 0;
    virtual void onChatLine(const std::string& cleanLine) = 0;
    virtual void resetGame() = 0;
    virtual std::vector<std::string> takeAnnouncements() = 0;
    virtual void stop() = 0;
};

// A queued job, as a view carries it (type 0 skin owner, 1 number).
struct JobInfo {
    int type = 0;
    std::string key, arg, kind;
};

// The view of one section of the Rust service (decoded by shadow/services_script.cpp from the Rust
// view lines, vigil-services/src/view.rs): the globals, the profiles the section touched (a full view:
// every profile and the whole name index) and the observed name's index entry.
struct ViewUpdate {
    bool full = false;
    int requests = 0, failures = 0;
    std::string lastError;
    double lastRequestMs = 0.0;
    std::vector<JobInfo> jobs;
    std::vector<std::string> announcements;
    bool inFlight = false;   // the job the worker took and has not finished (not digested)
    JobInfo inFlightJob;
    struct Entry {
        std::string key;
        bool exists = false;
        Profile profile;
    };
    std::vector<Entry> profiles;
    struct Name {
        std::string name;
        bool exists = false;
        std::string key;
    };
    std::vector<Name> names;
};

class Service {
public:
    static Service& instance();

    void stop();   // the driver stops the Rust service's worker

    // Game thread: a player was seen (call whenever the profile is refreshed).
    void observe(const std::string& key, const std::string& name, const std::string& uuid, const std::string& texturesBase64);
    // Explicit request from the UI (Identity tab, search, profile header).
    void requestSkinLookup(const std::string& key);
    // Game thread: every clean chat line (number denicker).
    void onChatLine(const std::string& cleanLine);
    void resetGame();   // new world

    // The view: what the Rust service holds.
    bool find(const std::string& key, Profile& out) const;
    bool findByName(const std::string& name, Profile& out) const;
    std::vector<Profile> nicked() const;
    ServiceStats stats() const;

    // Announcements for chat ("nick|real"), consumed by the runtime.
    std::vector<std::string> takeAnnouncements();

private:
    friend struct ::vigil::ServicesAccess;
    Service() = default;

    mutable std::mutex mu_;
    std::map<std::string, Profile> profiles_;
    std::map<std::string, std::string> byName_;  // lower-case name → key
    std::vector<JobInfo> jobs_;
    std::vector<std::string> announcements_;
    ServiceStats stats_;
    bool hasInFlight_ = false;
    JobInfo inFlight_;
    std::atomic<Driver*> driver_{nullptr};
};

}  // namespace vigil::identity
