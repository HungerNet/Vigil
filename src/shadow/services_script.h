#pragma once
// Vigil — the services script, C++ side (RUST_PLAN.md P6, P7A).
//
// Twin of rust/crates/vigil-services/src/script.rs, which documents the language. Since the P7A
// completion the C++ services are gone and the utilities are Rust: every call UtilitiesRuntime makes
// goes through a *client* here, which writes it as its services-script event, has the Rust services
// answer it (a ServicesCaller: the driver, services_driver.h) and returns the value read from the
// result line. The identity side reads what the Rust identity service writes: its views (decodeView)
// and the digest its results end with (resultDigest).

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

// Answers utility calls. `call` takes one event line and returns the Rust services' result line, or
// an empty line when they do not answer (stopped, unavailable): the client then answers as an idle
// service would (nothing due, no party, size 0). A result line the client cannot read is reported
// to `unreadable` (the driver treats it as a Rust failure) and answered idle too.
class ServicesCaller {
public:
    virtual ~ServicesCaller() = default;
    virtual std::string call(const std::string& event) = 0;
    virtual void unreadable(const std::string& event, const std::string& result) {
        (void)event;
        (void)result;
    }
};

// The utility objects UtilitiesRuntime uses, with the C++ objects' methods (the same events as the
// P6/P7A mirrors, byte for byte). Without a caller every call answers idle.
class AutoWhoClient {
public:
    void setCaller(ServicesCaller* c) { caller_ = c; }
    void setEnabled(bool on);
    bool onChat(const std::string& cleanLine, double nowMs, double delayMs);
    bool due(double nowMs);
    void markSent();
    void markFailed(double nowMs);
    void reset();
    bool enabled();   // aw.state
    bool pending();   // aw.state

private:
    ServicesCaller* caller_ = nullptr;
};

class PartyChatClient {
public:
    void setCaller(ServicesCaller* c) { caller_ = c; }
    void onChat(const std::string& cleanLine, double nowMs);
    std::vector<utilities::PartyAnnouncement> poll(double nowMs);
    void reset();

private:
    ServicesCaller* caller_ = nullptr;
};

class QueueClient {
public:
    void setCaller(ServicesCaller* c) { caller_ = c; }
    void setActive(bool active, double nowMs);
    bool active();          // qp.state
    void setMaxPartySize(int n, double nowMs);
    int maxPartySize();     // qp.state
    void onSpawn(int entityId, double nowMs);
    utilities::QueueResult poll(double nowMs);
    void reset();

private:
    ServicesCaller* caller_ = nullptr;
};

// The two pure functions: a mode label's maximum party size (0 unknown, 1 solo), and whether a shop's
// first slot names the Quick Buy menu.
int maxPartySizeFromMode(ServicesCaller* caller, const std::string& modeText);
bool isQuickBuyMenu(ServicesCaller* caller, const std::string& firstSlotName);

// Masks the Bordic key in an event or result line (the harness's request logs and outputs).
std::string maskSecrets(const std::string& line);

// ── The identity service: reading what the Rust identity service writes ───────────────────────

// The view lines of one section (vigil-services/src/view.rs). False: unreadable.
bool decodeView(const std::string& lines, identity::ViewUpdate& out);
// The digest a result line ends with ("d" + 16 hex digits). False: none.
bool resultDigest(const std::string& result, std::uint64_t& out);

}  // namespace vigil::shadow
