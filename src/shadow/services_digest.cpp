// Vigil — services digests and private access (services_access.h), twin of
// rust/crates/vigil-services/src/digest.rs.

#include "services_access.h"

#include <cctype>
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

std::uint64_t ServicesAccess::autoWho(const utilities::AutoWho& a) {
    Digest d;
    d.flag(a.enabled_);
    d.flag(a.scheduled_);
    d.num(a.lastTrigger_);
    d.num(a.scheduledAt_);
    d.integer(a.retries_);
    return d.h;
}

std::uint64_t ServicesAccess::partyChat(const utilities::PartyChatDetector& p) {
    Digest d;
    for (const auto* b : {&p.join_, &p.quit_}) {
        d.integer(static_cast<std::int64_t>(b->names.size()));
        for (const auto& n : b->names) d.text(n);
        d.integer(static_cast<std::int64_t>(b->seen.size()));
        for (const auto& s : b->seen) d.text(s);
        d.num(b->last);
    }
    return d.h;
}

std::uint64_t ServicesAccess::queue(const utilities::QueuePartyDetector& q) {
    Digest d;
    d.flag(q.active_);
    d.integer(q.maxParty_);
    d.flag(q.modeKnown_);
    d.num(q.analyzeAt_);
    d.flag(q.requeueAnnounced_);
    d.integer(static_cast<std::int64_t>(q.spawns_.size()));
    for (const auto& s : q.spawns_) {
        d.integer(s.first);
        d.num(s.second);
    }
    d.integer(static_cast<std::int64_t>(q.announcedIds_.size()));
    for (int id : q.announcedIds_) d.integer(id);
    return d.h;
}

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

void job(Digest& d, int type, const std::string& key, const std::string& arg, const std::string& kind) {
    d.integer(type);
    d.text(key);
    d.text(arg);
    d.text(kind);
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

}  // namespace

std::uint64_t ServicesAccess::identityEvent(const identity::Service& s, const std::vector<std::string>& touched,
                                            const std::string* nameEntry) {
    Digest d;
    d.integer(s.stats_.requests);
    d.integer(s.stats_.failures);
    d.text(s.stats_.lastError);
    d.num(s.stats_.lastRequestMs);
    d.integer(static_cast<std::int64_t>(s.jobs_.size()));
    for (const auto& j : s.jobs_) job(d, j.type == identity::Service::Job::SkinOwner ? 0 : 1, j.key, j.arg, j.kind);
    d.integer(static_cast<std::int64_t>(s.announcements_.size()));
    for (const auto& a : s.announcements_) d.text(a);
    d.integer(static_cast<std::int64_t>(s.profiles_.size()));
    d.integer(static_cast<std::int64_t>(s.byName_.size()));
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
    d.integer(s.stats_.requests);
    d.integer(s.stats_.failures);
    d.text(s.stats_.lastError);
    d.num(s.stats_.lastRequestMs);
    d.integer(static_cast<std::int64_t>(s.jobs_.size()));
    for (const auto& j : s.jobs_) job(d, j.type == identity::Service::Job::SkinOwner ? 0 : 1, j.key, j.arg, j.kind);
    d.integer(static_cast<std::int64_t>(s.announcements_.size()));
    for (const auto& a : s.announcements_) d.text(a);
    d.integer(static_cast<std::int64_t>(s.profiles_.size()));
    d.integer(static_cast<std::int64_t>(s.byName_.size()));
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

std::vector<std::string> ServicesAccess::profileKeysLocked(const identity::Service& s) {
    std::vector<std::string> out;
    out.reserve(s.profiles_.size());
    for (const auto& kv : s.profiles_) out.push_back(kv.first);
    return out;
}

std::unique_ptr<identity::Service> ServicesAccess::makeService(int pauseMs) {
    std::unique_ptr<identity::Service> s(new identity::Service());
    s->pauseMs_ = pauseMs;
    return s;
}

std::size_t ServicesAccess::queuedJobs(const identity::Service& s) {
    std::lock_guard<std::mutex> lk(s.mu_);
    return s.jobs_.size();
}

void ServicesAccess::setClock(identity::Service& s, std::function<double()> clock) {
    std::lock_guard<std::mutex> lk(s.mu_);
    s.clock_ = std::move(clock);
}

// ── The services switch (RUST_PLAN P7A) ──────────────────────────────────────────────────────

void ServicesAccess::setDriver(identity::Service& s, identity::Driver* d) { s.driver_.store(d); }

std::uint64_t ServicesAccess::applyView(identity::Service& s, const identity::ViewUpdate& v) {
    using Job = identity::Service::Job;
    auto toJob = [](const identity::JobInfo& j) {
        Job out;
        out.type = j.type == 0 ? Job::SkinOwner : Job::Number;
        out.key = j.key;
        out.arg = j.arg;
        out.kind = j.kind;
        return out;
    };
    std::lock_guard<std::mutex> lk(s.mu_);
    if (v.full) {
        s.profiles_.clear();
        s.byName_.clear();
    }
    s.stats_.requests = v.requests;
    s.stats_.failures = v.failures;
    s.stats_.lastError = v.lastError;
    s.stats_.lastRequestMs = v.lastRequestMs;
    s.jobs_.clear();
    for (const auto& j : v.jobs) s.jobs_.push_back(toJob(j));
    s.announcements_ = v.announcements;
    s.hasInFlight_ = v.inFlight;
    s.inFlight_ = toJob(v.inFlightJob);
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

void ServicesAccess::takeOver(identity::Service& s) {
    std::lock_guard<std::mutex> lk(s.mu_);
    s.driver_.store(nullptr);
    if (s.hasInFlight_) {
        s.jobs_.push_front(s.inFlight_);
        s.hasInFlight_ = false;
    }
    if (!s.jobs_.empty()) {
        s.ensureWorker();
        s.cv_.notify_one();
    }
}

void ServicesAccess::copyState(identity::Service& to, const identity::Service* from) {
    if (from == &to) return;
    // The standby is never locked by anything that then locks the façade, so the order is free.
    std::unique_lock<std::mutex> a(to.mu_, std::defer_lock);
    std::unique_lock<std::mutex> b;
    if (from) b = std::unique_lock<std::mutex>(from->mu_, std::defer_lock);
    if (from) std::lock(a, b);
    else a.lock();
    if (from) {
        to.profiles_ = from->profiles_;
        to.byName_ = from->byName_;
        to.jobs_ = from->jobs_;
        to.announcements_ = from->announcements_;
        to.stats_ = from->stats_;
        to.hasInFlight_ = from->replayHasJob_;
        to.inFlight_ = from->replayJob_;
    } else {
        to.profiles_.clear();
        to.byName_.clear();
        to.jobs_.clear();
        to.announcements_.clear();
        to.stats_ = identity::ServiceStats{};
        to.hasInFlight_ = false;
    }
}

std::unique_ptr<identity::Service> ServicesAccess::makeStandby() {
    std::unique_ptr<identity::Service> s(new identity::Service());
    s->replay_ = true;
    s->pauseMs_ = 0;
    return s;
}

void ServicesAccess::replay(identity::Service& s, const identity::TapEvent& in) {
    std::lock_guard<std::mutex> lk(s.mu_);
    s.replayLocked(in);
}

}  // namespace vigil
