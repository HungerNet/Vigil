#pragma once
// Vigil — the only door into the services' private state on the C++ side (RUST_PLAN.md P6, P7A).
//
// (Its engine counterpart, detection::EngineAccess, went with the engine model at the P7D completion.) The driver applies the Rust identity service's
// view to the façade and checks it; the offline harness creates private façades and compares the
// activity log (C++ until P7C) with its Rust twin. Nothing else may use it.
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
    // The activity log in full (takes its mutex), and the time Activity::add read for its newest entry.
    static std::uint64_t activity(const utilities::Activity& a);
    static double newestActivityTime(const utilities::Activity& a);

    // The façade's view, under its lock: the globals (statistics, the queue, announcements, the two
    // map sizes), the profiles touched, and an entry of the name index — what a Rust result line's
    // digest covers.
    static std::uint64_t identityEvent(const identity::Service& s, const std::vector<std::string>& touched,
                                       const std::string* nameEntry);
    // Everything (globals, every profile, the whole name index). identityFull takes the lock.
    static std::uint64_t identityFullLocked(const identity::Service& s);
    static std::uint64_t identityFull(const identity::Service& s);

    // The driver its changing calls go to (nullptr: none).
    static void setDriver(identity::Service& s, identity::Driver* d);
    // Applies one view under the façade's lock and returns its digest over the view's scope (the
    // touched profiles and name entry; a full view: everything) — what the Rust result line carries.
    static std::uint64_t applyView(identity::Service& s, const identity::ViewUpdate& v);
    // Forgets everything the façade shows (a view that could not be trusted, the services stopped).
    static void clearView(identity::Service& s);

    // Tests and the offline harness: a private façade; the jobs its view shows queued.
    static std::unique_ptr<identity::Service> makeFacade();
    static std::size_t queuedJobs(const identity::Service& s);
};

}  // namespace vigil
