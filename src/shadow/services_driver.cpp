#include "services_driver.h"

#include "services_access.h"
#include "vigil_rs.h"

#include "../core/log.h"

#include <chrono>

namespace vigil::shadow {

namespace {

using S = ServicesDriverStatus;

double microsSince(std::chrono::steady_clock::time_point t0) {
    return std::chrono::duration<double, std::micro>(std::chrono::steady_clock::now() - t0).count();
}

std::string opOf(const std::string& line) { return line.substr(0, line.find(' ')); }

bool isLive(int state) { return state == S::Running || state == S::Restarted; }

}  // namespace

ServicesDriver::~ServicesDriver() {
    // Never call Rust here (header). The hooks are kept with the handle.
    identity_.leak();
}

bool ServicesDriver::startLocked(std::string& why) {
    if (!utilities_.create()) {
        why = utilities_.failure();
        return false;
    }
    IdentityHooks hooks = hooks_;
    hooks.tap = [this](const std::string& e, const std::string& r, const std::string& v) { onSection(e, r, v); };
    if (!identity_.create(std::move(hooks))) {
        why = identity_.failure();
        utilities_.destroy();
        return false;
    }
    // The façade's first copy of this service: its whole (empty) state, checked.
    std::string full;
    std::uint64_t want = 0;
    identity::ViewUpdate u;
    if (identity_.view(full) != VIGIL_RS_OK || identity_.digest(want) != VIGIL_RS_OK || !decodeView(full, u) ||
        ServicesAccess::applyView(*facade_, u) != want) {
        why = identity_.failure().empty() ? "the first view of the Rust identity service does not match it" : identity_.failure();
        identity_.destroy();
        utilities_.destroy();
        return false;
    }
    return true;
}

bool ServicesDriver::start(identity::Service* facade, IdentityHooks hooks) {
    std::unique_lock<std::shared_mutex> lk(rustMu_);
    {
        std::lock_guard<std::mutex> il(infoMu_);
        reason_.clear();
        peak_ = pumpAverage_ = 0.0;
        pumpCount_ = 0;
    }
    calls_ = sections_ = viewChecks_ = requests_ = 0;
    pumpMicros_ = 0.0;
    {
        std::lock_guard<std::mutex> v(viewMu_);
        viewBroken_ = false;
        viewReason_.clear();
    }
    restarts_ = 0;
    ++gen_;
    retired_ = false;
    state_ = S::Unavailable;
    facade_ = facade;
    hooks.tap = nullptr;
    hooks_ = std::move(hooks);
    std::string why;
    if (!facade_) why = "no identity service to drive";
    if (why.empty() && startLocked(why)) {
        ServicesAccess::setDriver(*facade_, this);
        state_ = S::Running;
        log::writef("runtime", "services: the Rust services drive (%s)", utilities_.buildInfo().c_str());
        return true;
    }
    {
        std::lock_guard<std::mutex> il(infoMu_);
        reason_ = why;
    }
    log::writef("runtime", "services: the Rust services could not start (%s); the utilities and identity tools are off", why.c_str());
    return false;
}

void ServicesDriver::shutdown() {
    std::unique_lock<std::shared_mutex> lk(rustMu_);
    if (facade_) ServicesAccess::setDriver(*facade_, nullptr);
    ++gen_;
    retired_ = true;
    identity_.destroy();   // joins the worker
    utilities_.destroy();
    if (isLive(state_.load())) state_ = S::Stopped;
    std::lock_guard<std::mutex> il(infoMu_);
    if (reason_.empty()) reason_ = "shut down";
}

bool ServicesDriver::live() const { return isLive(state_.load()); }

// ── Failures ─────────────────────────────────────────────────────────────────────────────────

void ServicesDriver::fail(std::uint64_t gen, const std::string& reason) {
    std::unique_lock<std::shared_mutex> lk(rustMu_);
    if (gen != gen_ || !isLive(state_.load())) return;   // handled already (another thread saw it first)
    ++gen_;
    // Once abandon() returns, the old service calls no tap: nothing reaches the façade from it. Its
    // worker may still finish a request (against the old state, which is dropped).
    identity_.abandon();
    utilities_.destroy();
    bool broken = false;
    {
        std::lock_guard<std::mutex> v(viewMu_);
        broken = viewBroken_;
        viewBroken_ = false;
        viewReason_.clear();
    }
    std::string why = reason;
    if (restarts_ < kMaxRestarts) {
        ++restarts_;
        std::string startWhy;
        if (startLocked(startWhy)) {
            state_ = S::Restarted;
            {
                std::lock_guard<std::mutex> il(infoMu_);
                reason_ = why;
            }
            log::writef("runtime", "services: the Rust services failed (%s); fresh ones took over", why.c_str());
            return;
        }
        why += "; the restart failed: " + startWhy;
    } else {
        why += " (after a restart)";
    }
    // Stopped: idle answers, no requests; the façade keeps what it shows unless it was not the Rust state.
    if (broken) ServicesAccess::clearView(*facade_);
    state_ = S::Stopped;
    {
        std::lock_guard<std::mutex> il(infoMu_);
        reason_ = why;
    }
    log::writef("runtime", "services: the Rust services stopped: %s", why.c_str());
}

// ── Utilities ────────────────────────────────────────────────────────────────────────────────

std::string ServicesDriver::call(const std::string& event) {
    const auto t0 = std::chrono::steady_clock::now();
    std::string got, why;
    std::uint64_t gen = 0;
    bool ok = false;
    {
        std::shared_lock<std::shared_mutex> lk(rustMu_);
        if (!isLive(state_.load()) || !utilities_.exists()) return {};
        gen = gen_;
        ok = utilities_.run(event + "\n", got);
        if (!ok) why = utilities_.failure();
    }
    if (ok) {
        if (!got.empty() && got.back() == '\n') got.pop_back();
        if (got.empty() || got.find('\n') != std::string::npos) {
            ok = false;
            why = "the Rust services answered " + opOf(event) + " with " + (got.empty() ? "nothing" : "several results");
        }
    }
    if (!ok) {
        fail(gen, why);
        return {};
    }
    ++calls_;
    pumpMicros_ += microsSince(t0);
    return got;
}

void ServicesDriver::unreadable(const std::string& event, const std::string& result) {
    std::uint64_t gen = 0;
    {
        std::shared_lock<std::shared_mutex> lk(rustMu_);
        gen = gen_;
    }
    fail(gen, "a result of " + opOf(event) + " that cannot be read (" + result.substr(0, 60) + ")");
}

// ── Identity ─────────────────────────────────────────────────────────────────────────────────

namespace {

// One call on the Rust identity service, under the shared lock; a failure is handed to `fail`.
template <class F>
void identityCall(std::shared_mutex& mu, const std::atomic<int>& state, const std::uint64_t& gen, RustIdentity& id, F f,
                  const std::function<void(std::uint64_t, const std::string&)>& fail) {
    std::uint64_t g = 0;
    std::string why;
    {
        std::shared_lock<std::shared_mutex> lk(mu);
        if (!isLive(state.load())) return;
        g = gen;
        if (f() == VIGIL_RS_OK) return;
        why = id.failure();
    }
    fail(g, why);
}

}  // namespace

void ServicesDriver::observe(const std::string& key, const std::string& name, const std::string& uuid, const std::string& texturesBase64) {
    identityCall(rustMu_, state_, gen_, identity_, [&] { return identity_.observe(key, name, uuid, texturesBase64); },
                 [this](std::uint64_t g, const std::string& w) { fail(g, w); });
}

void ServicesDriver::requestSkinLookup(const std::string& key) {
    identityCall(rustMu_, state_, gen_, identity_, [&] { return identity_.request(key); },
                 [this](std::uint64_t g, const std::string& w) { fail(g, w); });
}

void ServicesDriver::onChatLine(const std::string& cleanLine) {
    identityCall(rustMu_, state_, gen_, identity_, [&] { return identity_.chat(cleanLine); },
                 [this](std::uint64_t g, const std::string& w) { fail(g, w); });
}

void ServicesDriver::resetGame() {
    identityCall(rustMu_, state_, gen_, identity_, [&] { return identity_.reset(); },
                 [this](std::uint64_t g, const std::string& w) { fail(g, w); });
}

std::vector<std::string> ServicesDriver::takeAnnouncements() {
    std::vector<std::string> out;
    identityCall(rustMu_, state_, gen_, identity_, [&] { return identity_.take(out); },
                 [this](std::uint64_t g, const std::string& w) { fail(g, w); });
    return out;
}

void ServicesDriver::stop() {
    identityCall(rustMu_, state_, gen_, identity_, [&] { return identity_.stop(); },
                 [this](std::uint64_t g, const std::string& w) { fail(g, w); });
}

// The Rust service's tap: any thread, under the Rust service's lock. Applies the view to the façade
// and checks it. Never takes rustMu_ (a restart holds it while freeing the handle, which waits for a
// section in progress).
void ServicesDriver::onSection(const std::string& event, const std::string& result, const std::string& view) {
    if (retired_.load()) return;
    ++sections_;
    if (result.rfind("id.begin ", 0) == 0) ++requests_;
    // The harness's listener first: it must count a section before the view shows its effect (a
    // quiescent session waits until the view's queue is empty and every job taken is done).
    if (listener_) listener_(event, result);
    {
        std::lock_guard<std::mutex> v(viewMu_);
        if (viewBroken_) return;   // the next pump restarts; the façade keeps its last good state meanwhile
    }
    std::string broken;
    identity::ViewUpdate u;
    std::uint64_t want = 0;
    if (!decodeView(view, u) || !resultDigest(result, want)) {
        broken = "an unreadable view (" + opOf(event) + ")";
    } else {
        if (corruptView_.exchange(false)) ++u.requests;   // tests: a view that is not the Rust state
        if (ServicesAccess::applyView(*facade_, u) != want) broken = "the view of " + opOf(event) + " is not the Rust state";
    }
    std::lock_guard<std::mutex> v(viewMu_);
    if (broken.empty()) {
        ++viewChecks_;
    } else if (!viewBroken_) {
        viewBroken_ = true;
        viewReason_ = broken;
    }
}

// ── The pump ─────────────────────────────────────────────────────────────────────────────────

void ServicesDriver::flush() {
    if (!isLive(state_.load())) return;
    const auto t0 = std::chrono::steady_clock::now();
    std::uint64_t gen = 0;
    std::string why;
    {
        std::shared_lock<std::shared_mutex> lk(rustMu_);
        if (!isLive(state_.load())) return;
        gen = gen_;
        {
            std::lock_guard<std::mutex> v(viewMu_);
            if (viewBroken_) why = viewReason_;
        }
        if (why.empty() && identity_.status() != VIGIL_RS_OK) why = identity_.failure();
    }
    if (!why.empty()) fail(gen, why);
    account(pumpMicros_ + microsSince(t0));
    pumpMicros_ = 0.0;
}

void ServicesDriver::account(double micros) {
    std::lock_guard<std::mutex> il(infoMu_);
    if (micros > peak_) peak_ = micros;
    // A running average of the pump cost (all pumps since the start).
    static constexpr double kAlpha = 0.01;
    pumpAverage_ = pumpCount_ == 0 ? micros : pumpAverage_ + kAlpha * (micros - pumpAverage_);
    ++pumpCount_;
}

ServicesDriverStatus ServicesDriver::status() const {
    S s;
    s.state = static_cast<S::State>(state_.load());
    s.calls = calls_.load();
    s.sections = sections_.load();
    s.viewChecks = viewChecks_.load();
    s.requests = requests_.load();
    {
        std::shared_lock<std::shared_mutex> lk(rustMu_);
        s.restarts = restarts_;
        s.buildInfo = utilities_.buildInfo();
        s.abi = utilities_.abi();
    }
    std::lock_guard<std::mutex> il(infoMu_);
    s.reason = reason_;
    s.avgMicros = pumpAverage_;
    s.peakMicros = peak_;
    return s;
}

}  // namespace vigil::shadow
