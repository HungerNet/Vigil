#pragma once
// Vigil identity tools — denickers, restored from the legacy client and integrated into
// investigations.
//
//   Nick detection     Hypixel gives nicked players version-1 UUIDs (real accounts use version 4).
//   Skin denicker      The signed `textures` property names the account that owns the skin. When a
//                      nicked player keeps their own skin, that account is the player. Hypixel's
//                      pool of nick skins is embedded, so pool skins are recognised and never
//                      looked up. The owner's current name comes from Mojang's public session
//                      server (one request per nicked player).
//   Number denicker    Bed Wars announces lifetime counters ("final #23,835", "bed #21,362"). With
//                      the user's own Bordic API key, each counter maps to candidate accounts;
//                      intersecting finals and beds narrows the candidates.
//
// Privacy: no analytics, telemetry or reporting. Requests are made only for nicked players, only
// to the endpoints above, from a worker thread, with a generic user agent. Each lookup is shown in
// the player's Identity tab. Everything can be switched off in Utilities → Identity tools.

#include <atomic>
#include <condition_variable>
#include <cstdint>
#include <deque>
#include <functional>
#include <map>
#include <mutex>
#include <set>
#include <string>
#include <thread>
#include <vector>

namespace vigil {
struct Setting;
// The shadow's digests and the offline harness read private state (src/shadow/services_access.h).
struct ServicesAccess;
}

namespace vigil::identity {

// ── Pure helpers (unit-tested) ────────────────────────────────────────────────────────────────
int uuidVersion(const std::string& uuid);                 // 0 when malformed
std::string normalizeUuid(const std::string& any);        // dashed lower-case, empty when invalid
bool base64Decode(const std::string& in, std::string& out);
struct Textures {
    std::string skinUrl;
    std::string skinHash;      // last path segment of the skin URL
    std::string profileId;     // owner of the skin (dashed uuid)
    std::string profileName;   // owner's name when the texture was signed
};
bool decodeTextures(const std::string& base64Value, Textures& out);
bool isNickPoolSkin(const std::string& skinHash);
int nickPoolSize();
std::vector<std::string> nickPoolList();   // sorted (the services fixture, RUST_PLAN P6)
// Bed Wars lifetime counters.
bool parseFinalKill(const std::string& cleanLine, std::string& killer, std::string& number);
bool parseBedBreak(const std::string& cleanLine, std::string& breaker, std::string& number);

// ── State ─────────────────────────────────────────────────────────────────────────────────────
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
// reads as off / empty, exactly as the null checks did). Each section reads them once, at its start.
struct Config {
    bool skinDenick = false;
    bool autoLookup = false;
    bool numberDenick = false;
    bool announce = false;
    std::string bordicKey;
};
Config currentConfig();

class Service;

// One section the service ran under its mutex, with what it read from outside (settings, the clock,
// a fetch result) — recorded only while a tap is installed (the shadow of RUST_PLAN P6, the offline
// harness), so that the Rust services can replay exactly this step (P6_PLAN.md §3.3).
struct TapEvent {
    enum Kind { Observe, Request, Chat, Reset, Take, Stop, Job, Begin, End, Done };
    Kind kind = Observe;
    std::string key, name, uuid, textures;   // Observe (key: also Request)
    std::string line;                        // Chat
    Config cfg;                              // Observe, Request, Chat, Done
    bool clockRead = false;                  // whether the section read the clock, and the value
    double now = 0.0;
    bool hasJob = false;                     // Job, Done: the job (type 0 skin owner, 1 number)
    int jobType = 0;
    std::string jobKey, jobArg, jobKind;
    std::string url, bordicKey;              // Begin: the request and the key the worker read
    bool ok = false;                         // End, Done: the fetch result
    int status = 0;
    std::string body, error;
    bool touched = false;                    // Chat: the profile it reached
    std::string touchedKey;
    std::string logLine;                     // Done: the "identity" log line written
    std::vector<std::string> taken;          // Take: the announcements taken
};
// Called under the service's mutex, after the section: must not call the service back.
using Tap = std::function<void(const TapEvent&, const Service&)>;

// RUST_PLAN P7A (the services switch, P7_PLAN.md §3.4): who decides. With a driver set, the calls
// that change the service go to the driver (the Rust identity service, src/shadow/services_driver.h)
// and this object holds a *view* of the driver's state — applied after every section the driver runs
// and checked against it — which `find`, `findByName`, `nicked` and `stats` read. Without one, this
// object is the C++ service, as before.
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

// The view of one section of the driver (decoded by shadow/services_script.cpp from the Rust view
// lines, vigil-services/src/view.rs): the globals, the profiles the section touched (a full view:
// every profile and the whole name index) and the observed name's index entry.
struct ViewUpdate {
    bool full = false;
    int requests = 0, failures = 0;
    std::string lastError;
    double lastRequestMs = 0.0;
    std::vector<JobInfo> jobs;
    std::vector<std::string> announcements;
    bool inFlight = false;   // the job the driver's worker took and has not finished (not digested)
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
    // Performs one HTTPS GET. Returns false on transport failure.
    using Fetch = std::function<bool(const std::string& url, int& status, std::string& body, std::string& error)>;

    static Service& instance();
    ~Service();

    void setFetcher(Fetch f);   // default: WinHTTP (src/net)
    void setTap(Tap tap);       // nullptr removes it
    void stop();

    // Game thread: a player was seen (call whenever the profile is refreshed).
    void observe(const std::string& key, const std::string& name, const std::string& uuid, const std::string& texturesBase64);
    // Explicit request from the UI (Identity tab, search, profile header).
    void requestSkinLookup(const std::string& key);
    // Game thread: every clean chat line (number denicker).
    void onChatLine(const std::string& cleanLine);
    void resetGame();   // new world

    bool find(const std::string& key, Profile& out) const;
    bool findByName(const std::string& name, Profile& out) const;
    std::vector<Profile> nicked() const;
    ServiceStats stats() const;

    // Announcements for chat ("nick → real"), consumed by the runtime.
    std::vector<std::string> takeAnnouncements();

private:
    friend struct ::vigil::ServicesAccess;
    struct Job {
        enum Type { SkinOwner, Number } type = SkinOwner;
        std::string key;
        std::string arg;     // uuid (no dashes) or counter number
        std::string kind;    // "finals" / "beds"
    };
    Service() = default;
    void ensureWorker();
    void worker();
    bool fetch(const std::string& url, const std::string& bordicKey, int& status, std::string& body, std::string& error);
    void runSkinJob(const Job& j);
    void runNumberJob(const Job& j);
    void queueSkinLocked(Profile& p, const Config& cfg);
    void observeLocked(const std::string& key, const std::string& name, const std::string& uuid, const std::string& texturesBase64,
                       const Config& cfg);
    // The locked part of a counter line; `e` records the profile it reached.
    void chatLocked(const std::string& who, const std::string& number, const std::string& kind, const Config& cfg, TapEvent& e);
    void resetLocked();
    // A request's URL (the Bordic key is used for number jobs only).
    static std::string requestUrl(const Job& j, const std::string& bordicKey);
    // The last section of a job: the result reaches the profile (the response already parsed).
    void completeSkinLocked(const Job& j, int status, const std::string& error, const std::string& name, const std::string& id,
                            const Config& cfg, std::string& logged);
    void completeNumberLocked(const Job& j, bool ok, int status, const std::vector<std::string>& names, const Config& cfg);
    // P7A: the C++ standby performs, in *replay mode*, the section `in` describes with the values it
    // carries (settings, clock, fetch result) — no worker, no registry, no clock, no log — and emits it.
    void replayLocked(const TapEvent& in);
    // Under mu_: the wall clock, remembered for the tap; and the tap call that ends a section.
    double clockLocked();
    void emitLocked(TapEvent& e);

    mutable std::mutex mu_;
    std::condition_variable cv_;
    std::thread thread_;
    bool stop_ = false;
    bool running_ = false;
    std::deque<Job> jobs_;
    std::map<std::string, Profile> profiles_;
    std::map<std::string, std::string> byName_;  // lower-case name → key
    std::vector<std::string> announcements_;
    ServiceStats stats_;
    Fetch fetch_;
    Tap tap_;
    std::atomic<bool> tapping_{false};   // read without the lock by onChatLine's early return
    bool clockRead_ = false;
    double clockValue_ = 0.0;
    int pauseMs_ = 150;                  // between jobs; the offline harness shortens it
    std::function<double()> clock_;      // the offline harness's deterministic clock (empty: the wall clock)
    // P7A: the driver (view mode) and its job in flight; the standby's replay mode and its job.
    std::atomic<Driver*> driver_{nullptr};
    bool hasInFlight_ = false;
    Job inFlight_;
    bool replay_ = false;
    double replayNow_ = 0.0;
    bool replayHasJob_ = false;
    Job replayJob_;
};

}  // namespace vigil::identity
