// Vigil — services digests and private access (services_access.h), twin of
// rust/crates/vigil-services/src/digest.rs.

#include "services_access.h"

#include <cstring>
#include <mutex>

namespace vigil {

namespace {

struct Digest {
    std::uint64_t h = 1469598103934665603ull;
    void word(std::uint64_t v) {
        h = (h ^ v) * 1099511628211ull;
        h ^= h >> 32;
    }
    void integer(std::int64_t v) { word(static_cast<std::uint64_t>(v)); }
    void num(double v) {
        std::uint64_t b;
        std::memcpy(&b, &v, sizeof b);
        word(b);
    }
    void flag(bool b) { word(b ? 1u : 0u); }
    void text(const std::string& s) {
        integer(static_cast<std::int64_t>(s.size()));
        for (unsigned char c : s) word(c);
    }
};

}  // namespace

std::uint64_t ServicesAccess::activity(const utilities::Activity& a) {
    std::lock_guard<std::mutex> lk(a.mu_);
    Digest d;
    d.integer(static_cast<std::int64_t>(a.entries_.size()));
    for (const auto& e : a.entries_) {
        d.num(e.timeMs);
        d.integer(static_cast<int>(e.kind));
        d.text(e.text);
        d.flag(e.highlight);
    }
    for (int c : a.counts_) d.integer(c);
    return d.h;
}

double ServicesAccess::newestActivityTime(const utilities::Activity& a) {
    std::lock_guard<std::mutex> lk(a.mu_);
    return a.entries_.empty() ? 0.0 : a.entries_.front().timeMs;
}

namespace {

void job(Digest& d, const identity::JobInfo& j) {
    d.integer(j.type);
    d.text(j.key);
    d.text(j.arg);
    d.text(j.kind);
}

void profile(Digest& d, const std::string& key, const identity::Profile* p) {
    d.text(key);
    d.flag(p != nullptr);
    if (!p) return;
    d.text(p->key);
    d.text(p->name);
    d.text(p->uuid);
    d.integer(p->uuidVersion);
    d.flag(p->nicked);
    d.text(p->textures.skinUrl);
    d.text(p->textures.skinHash);
    d.text(p->textures.profileId);
    d.text(p->textures.profileName);
    d.integer(static_cast<int>(p->skin));
    d.integer(static_cast<int>(p->skinLookup));
    d.text(p->realName);
    d.text(p->realUuid);
    d.text(p->skinNote);
    d.integer(static_cast<int>(p->numberLookup));
    d.text(p->finalsNumber);
    d.text(p->bedsNumber);
    d.flag(p->finalsChecked);
    d.flag(p->bedsChecked);
    d.integer(static_cast<std::int64_t>(p->candidates.size()));
    for (const auto& c : p->candidates) d.text(c);
    d.text(p->numberNote);
    d.num(p->updatedMs);
}

// The globals: statistics, the queue, announcements, the two map sizes.
void globals(Digest& d, const identity::ServiceStats& stats, const std::vector<identity::JobInfo>& jobs,
             const std::vector<std::string>& announcements, std::size_t profiles, std::size_t names) {
    d.integer(stats.requests);
    d.integer(stats.failures);
    d.text(stats.lastError);
    d.num(stats.lastRequestMs);
    d.integer(static_cast<std::int64_t>(jobs.size()));
    for (const auto& j : jobs) job(d, j);
    d.integer(static_cast<std::int64_t>(announcements.size()));
    for (const auto& a : announcements) d.text(a);
    d.integer(static_cast<std::int64_t>(profiles));
    d.integer(static_cast<std::int64_t>(names));
}

}  // namespace

std::uint64_t ServicesAccess::identityEvent(const identity::Service& s, const std::vector<std::string>& touched,
                                            const std::string* nameEntry) {
    Digest d;
    globals(d, s.stats_, s.jobs_, s.announcements_, s.profiles_.size(), s.byName_.size());
    d.integer(static_cast<std::int64_t>(touched.size()));
    for (const auto& k : touched) {
        auto it = s.profiles_.find(k);
        profile(d, k, it == s.profiles_.end() ? nullptr : &it->second);
    }
    if (nameEntry) {
        d.text(*nameEntry);
        auto it = s.byName_.find(*nameEntry);
        d.flag(it != s.byName_.end());
        if (it != s.byName_.end()) d.text(it->second);
    }
    return d.h;
}

std::uint64_t ServicesAccess::identityFullLocked(const identity::Service& s) {
    Digest d;
    globals(d, s.stats_, s.jobs_, s.announcements_, s.profiles_.size(), s.byName_.size());
    for (const auto& [k, p] : s.profiles_) profile(d, k, &p);
    for (const auto& [n, k] : s.byName_) {
        d.text(n);
        d.text(k);
    }
    return d.h;
}

std::uint64_t ServicesAccess::identityFull(const identity::Service& s) {
    std::lock_guard<std::mutex> lk(s.mu_);
    return identityFullLocked(s);
}

void ServicesAccess::setDriver(identity::Service& s, identity::Driver* d) { s.driver_.store(d); }

std::uint64_t ServicesAccess::applyView(identity::Service& s, const identity::ViewUpdate& v) {
    std::lock_guard<std::mutex> lk(s.mu_);
    if (v.full) {
        s.profiles_.clear();
        s.byName_.clear();
    }
    s.stats_.requests = v.requests;
    s.stats_.failures = v.failures;
    s.stats_.lastError = v.lastError;
    s.stats_.lastRequestMs = v.lastRequestMs;
    s.jobs_ = v.jobs;
    s.announcements_ = v.announcements;
    s.hasInFlight_ = v.inFlight;
    s.inFlight_ = v.inFlightJob;
    std::vector<std::string> touched;
    touched.reserve(v.profiles.size());
    for (const auto& e : v.profiles) {
        if (e.exists) s.profiles_[e.key] = e.profile;
        else s.profiles_.erase(e.key);
        touched.push_back(e.key);
    }
    for (const auto& n : v.names) {
        if (n.exists) s.byName_[n.name] = n.key;
        else s.byName_.erase(n.name);
    }
    if (v.full) return identityFullLocked(s);
    return identityEvent(s, touched, v.names.empty() ? nullptr : &v.names.front().name);
}

void ServicesAccess::clearView(identity::Service& s) {
    std::lock_guard<std::mutex> lk(s.mu_);
    s.profiles_.clear();
    s.byName_.clear();
    s.jobs_.clear();
    s.announcements_.clear();
    s.stats_ = identity::ServiceStats{};
    s.hasInFlight_ = false;
    s.inFlight_ = identity::JobInfo{};
}

std::unique_ptr<identity::Service> ServicesAccess::makeFacade() { return std::unique_ptr<identity::Service>(new identity::Service()); }

std::size_t ServicesAccess::queuedJobs(const identity::Service& s) {
    std::lock_guard<std::mutex> lk(s.mu_);
    return s.jobs_.size();
}

}  // namespace vigil
