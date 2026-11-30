#pragma once
// Vigil — the only door into the services' private state (RUST_PLAN.md P6, P6_PLAN.md §3.3).
//
// Like detection::EngineAccess for the engine model: the services shadow and the offline harness
// digest the C++ services' state and the harness creates private identity services. Nothing else
// may use it.
//
// The digests are the twins of rust/crates/vigil-services/src/digest.rs: the same fields in the same
// order, hashed like the engine's shadow digests (integers as int64 words, floating point as the
// bits of the double, booleans as 0/1 words, strings as their length then byte by byte; every step
// h <- mix((h ^ x) * P), mix(h) = h ^ (h >> 32)).

#include "../identity/identity.h"
#include "../utilities/utilities.h"

#include <cstdint>
#include <memory>
#include <string>
#include <vector>

namespace vigil {

struct ServicesAccess {
    // Utilities: each object in full.
    static std::uint64_t autoWho(const utilities::AutoWho& a);
    static std::uint64_t partyChat(const utilities::PartyChatDetector& p);
    static std::uint64_t queue(const utilities::QueuePartyDetector& q);
    static std::uint64_t activity(const utilities::Activity& a);   // takes its mutex
    // The time Activity::add read for its newest entry (the harness records it).
    static double newestActivityTime(const utilities::Activity& a);

    // Identity, called under the service's mutex (from a tap): the globals (statistics, the queue,
    // announcements, the two map sizes), the profiles touched, and an entry of the name index.
    static std::uint64_t identityEvent(const identity::Service& s, const std::vector<std::string>& touched,
                                       const std::string* nameEntry);
    // Everything (globals, every profile, the whole name index). identityFull takes the lock.
    static std::uint64_t identityFullLocked(const identity::Service& s);
    static std::uint64_t identityFull(const identity::Service& s);
    // Every profile key (key order), under the lock (a reset touches them all).
    static std::vector<std::string> profileKeysLocked(const identity::Service& s);

    // The offline harness: a private service with a shorter pause between jobs; its queue and
    // in-flight state for quiescent stepping.
    static std::unique_ptr<identity::Service> makeService(int pauseMs);
    static std::size_t queuedJobs(const identity::Service& s);
};

}  // namespace vigil
