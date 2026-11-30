#pragma once
// Vigil — the services script, C++ side (RUST_PLAN.md P6, P6_PLAN.md §3.3).
//
// Twin of rust/crates/vigil-services/src/script.rs, which documents the language. The C++ side never
// parses a script: it *produces* one. Every call the runtime makes on a utility object goes through a
// mirror here, which runs the C++ object and hands a recorder the event line and the C++ result line;
// every section the identity service runs under its mutex reaches a tap, which formats the same two
// lines (identityLines). The Rust services run the events and must return the same results.

#include "../identity/identity.h"
#include "../utilities/utilities.h"

#include <cstdint>
#include <string>
#include <vector>

namespace vigil::shadow {

// Tokens (script.rs `tok_*`).
std::string tokBool(bool b);
std::string tokNum(double v);                 // "x" + the 16 hex digits of the bits
std::string tokBytes(const std::string& s);   // lower-case hex, "-" when empty
std::string tokDigest(std::uint64_t v);       // "d" + 16 hex digits
std::string tokCfg(const identity::Config& c);

// Receives (event, C++ result) pairs. `recording()` false: the mirrors skip the formatting.
class ServicesRecorder {
public:
    virtual ~ServicesRecorder() = default;
    virtual bool recording() const = 0;
    virtual void record(std::string event, std::string result) = 0;
};

// The utility objects UtilitiesRuntime owns, with the same methods; each call is recorded.
class AutoWhoMirror {
public:
    void setRecorder(ServicesRecorder* r) { rec_ = r; }
    void setEnabled(bool on);
    bool enabled() const { return a_.enabled(); }
    bool onChat(const std::string& cleanLine, double nowMs, double delayMs);
    bool due(double nowMs);
    void markSent();
    void markFailed(double nowMs);
    void reset();
    bool pending() const { return a_.pending(); }
    const utilities::AutoWho& object() const { return a_; }

private:
    void put(std::string event, std::string result);
    utilities::AutoWho a_;
    ServicesRecorder* rec_ = nullptr;
};

class PartyChatMirror {
public:
    void setRecorder(ServicesRecorder* r) { rec_ = r; }
    void onChat(const std::string& cleanLine, double nowMs);
    std::vector<utilities::PartyAnnouncement> poll(double nowMs);
    void reset();
    const utilities::PartyChatDetector& object() const { return p_; }

private:
    utilities::PartyChatDetector p_;
    ServicesRecorder* rec_ = nullptr;
};

class QueueMirror {
public:
    void setRecorder(ServicesRecorder* r) { rec_ = r; }
    void setActive(bool active, double nowMs);
    bool active() const { return q_.active(); }
    void setMaxPartySize(int n, double nowMs);
    int maxPartySize() const { return q_.maxPartySize(); }
    void onSpawn(int entityId, double nowMs);
    utilities::QueuePartyDetector::Result poll(double nowMs);
    void reset();
    const utilities::QueuePartyDetector& object() const { return q_; }

private:
    utilities::QueuePartyDetector q_;
    ServicesRecorder* rec_ = nullptr;
};

// The two pure functions, recorded at their call sites.
int recordedMaxPartySize(ServicesRecorder* rec, const std::string& modeText);
bool recordedQuickBuy(ServicesRecorder* rec, const std::string& firstSlotName);

// The activity log (offline only: P6_PLAN.md A9). `add` records the time the C++ object read.
class ActivityMirror {
public:
    void setRecorder(ServicesRecorder* r) { rec_ = r; }
    void add(utilities::Kind kind, const std::string& text, bool highlight);
    std::vector<utilities::ActivityEntry> recent(int max);
    std::vector<utilities::ActivityEntry> recent(utilities::Kind kind, int max);
    int count(utilities::Kind kind);
    void clear();
    const utilities::Activity& object() const { return a_; }

private:
    utilities::Activity a_;
    ServicesRecorder* rec_ = nullptr;
};

// The event and result lines of one identity section (called by a tap, under the service's mutex).
void identityLines(const identity::TapEvent& e, const identity::Service& s, std::string& event, std::string& result);
// "id.final" and its result (the whole state), taking the service's lock.
void identityFinal(const identity::Service& s, std::string& event, std::string& result);

// Masks the Bordic key in an event or result line (difference reports, request logs).
std::string maskSecrets(const std::string& line);

}  // namespace vigil::shadow
