#include "services_driver.h"

#include "services_access.h"
#include "vigil_rs.h"

#include "../core/log.h"
#include "core/version.h"

#include <chrono>
#include <ctime>
#include <filesystem>
#include <fstream>

namespace vigil::shadow {

namespace {

using S = ServicesDriverStatus;

double microsSince(std::chrono::steady_clock::time_point t0) {
    return std::chrono::duration<double, std::micro>(std::chrono::steady_clock::now() - t0).count();
}

std::string opOf(const std::string& line) { return line.substr(0, line.find(' ')); }

constexpr std::size_t kRecent = 64;

}  // namespace

ServicesDriver::~ServicesDriver() {
    // Never call Rust here (header). The hooks are kept with the handle.
    identity_.leak();
}

bool ServicesDriver::start(bool standby, identity::Service* facade, const std::string& reportDirectory, IdentityHooks hooks) {
    std::unique_lock<std::shared_mutex> lk(rustMu_);
    {
        std::lock_guard<std::mutex> il(infoMu_);
        reason_.clear();
        standbyReason_.clear();
        reportPath_.clear();
        reportDir_ = reportDirectory;
        recent_.clear();
        peak_ = pumpAverage_ = 0.0;
        pumpCount_ = 0;
    }
    events_ = requests_ = rustCalls_ = sections_ = viewChecks_ = 0;
    costs_.clear();
    costSum_ = pumpMicros_ = 0.0;
    {
        std::lock_guard<std::mutex> q(queueMu_);
        tapped_.clear();
        tapOverflow_ = viewBroken_ = false;
        viewReason_.clear();
    }
    retired_ = false;
    standbyState_ = S::Off;
    driver_ = S::Unavailable;
    auto unavailable = [&](const std::string& why) {
        std::lock_guard<std::mutex> il(infoMu_);
        reason_ = why;
        log::writef("runtime", "services: the Rust services could not start (%s); the C++ services drive", why.c_str());
        return false;
    };
    if (!facade) return unavailable("no identity service to drive");
    if (!utilities_.create()) return unavailable(utilities_.failure());
    hooks.tap = [this](const std::string& e, const std::string& r, const std::string& v) { onSection(e, r, v); };
    if (!identity_.create(std::move(hooks))) {
        utilities_.destroy();
        return unavailable(identity_.failure());
    }
    // The façade's first copy: the Rust service's whole (empty) state, checked.
    std::string full;
    std::uint64_t want = 0;
    identity::ViewUpdate u;
    if (identity_.view(full) != VIGIL_RS_OK || identity_.digest(want) != VIGIL_RS_OK || !decodeView(full, u) ||
        ServicesAccess::applyView(*facade, u) != want) {
        const std::string why = identity_.failure().empty() ? "the first view of the Rust identity service does not match it" : identity_.failure();
        identity_.destroy();
        utilities_.destroy();
        return unavailable(why);
    }
    facade_ = facade;
    if (standby) {
        standby_ = ServicesAccess::makeStandby();
        standby_->setTap([this](const identity::TapEvent& e, const identity::Service& s) { identityLines(e, s, standbyEvent_, standbyResult_); });
        standbyState_ = S::Comparing;
    } else {
        standby_.reset();
        std::lock_guard<std::mutex> il(infoMu_);
        standbyReason_ = "switched off (diagnostics.servicesShadow)";
    }
    ServicesAccess::setDriver(*facade_, this);
    driver_ = S::Rust;
    log::writef("runtime", "services: the Rust services drive (%s); C++ standby %s", utilities_.buildInfo().c_str(), standby ? "on" : "off");
    return true;
}

void ServicesDriver::shutdown() {
    std::unique_lock<std::shared_mutex> lk(rustMu_);
    if (facade_) ServicesAccess::setDriver(*facade_, nullptr);
    retired_ = true;
    identity_.destroy();   // joins the worker
    utilities_.destroy();
    standby_.reset();
    standbyState_ = S::Off;
}

bool ServicesDriver::driving() const { return driver_.load() == S::Rust; }

bool ServicesDriver::standby() const { return driver_.load() == S::Rust && standbyState_.load() == S::Comparing; }

// ── Utilities ────────────────────────────────────────────────────────────────────────────────

std::string ServicesDriver::drive(const std::string& event, const std::string& cppResult) {
    const auto t0 = std::chrono::steady_clock::now();
    std::string got;
    bool ok = false;
    {
        std::shared_lock<std::shared_mutex> lk(rustMu_);
        if (driver_.load() != S::Rust || !utilities_.exists()) return {};
        ok = utilities_.run(event + "\n", got);
    }
    if (!ok) {
        takeOver(utilities_.failure());
        return {};
    }
    if (!got.empty() && got.back() == '\n') got.pop_back();
    if (got.empty() || got.find('\n') != std::string::npos) {
        takeOver("the Rust services answered " + opOf(event) + " with " + (got.empty() ? "nothing" : "several results"));
        return {};
    }
    ++rustCalls_;
    if (corruptRust_.exchange(false)) got.back() = got.back() == '0' ? '1' : '0';   // tests: another digest
    if (!cppResult.empty() && standbyState_.load() == S::Comparing) compareAndRemember(event, cppResult, got);
    pumpMicros_ += microsSince(t0);
    return got;
}

void ServicesDriver::failed(const std::string& why) { takeOver(why); }

void ServicesDriver::compareAndRemember(const std::string& event, const std::string& cpp, const std::string& rust) {
    {
        std::lock_guard<std::mutex> il(infoMu_);
        recent_.emplace_back(event, cpp, rust);
        while (recent_.size() > kRecent) recent_.pop_front();
    }
    if (cpp != rust) {
        difference(event, cpp, rust);
        return;
    }
    ++events_;
    if (rust.rfind("id.begin ", 0) == 0) ++requests_;
}

// ── Identity ─────────────────────────────────────────────────────────────────────────────────

void ServicesDriver::identityFailed(int status) {
    (void)status;
    takeOver(identity_.failure());
}

void ServicesDriver::observe(const std::string& key, const std::string& name, const std::string& uuid, const std::string& texturesBase64) {
    int st = -1;
    {
        std::shared_lock<std::shared_mutex> lk(rustMu_);
        if (driver_.load() == S::Rust) st = identity_.observe(key, name, uuid, texturesBase64);
    }
    if (st == VIGIL_RS_OK) return;
    if (st != -1) identityFailed(st);
    facade_->observe(key, name, uuid, texturesBase64);   // the C++ service, now driving
}

void ServicesDriver::requestSkinLookup(const std::string& key) {
    int st = -1;
    {
        std::shared_lock<std::shared_mutex> lk(rustMu_);
        if (driver_.load() == S::Rust) st = identity_.request(key);
    }
    if (st == VIGIL_RS_OK) return;
    if (st != -1) identityFailed(st);
    facade_->requestSkinLookup(key);
}

void ServicesDriver::onChatLine(const std::string& cleanLine) {
    int st = -1;
    {
        std::shared_lock<std::shared_mutex> lk(rustMu_);
        if (driver_.load() == S::Rust) st = identity_.chat(cleanLine);
    }
    if (st == VIGIL_RS_OK) return;
    if (st != -1) identityFailed(st);
    facade_->onChatLine(cleanLine);
}

void ServicesDriver::resetGame() {
    int st = -1;
    {
        std::shared_lock<std::shared_mutex> lk(rustMu_);
        if (driver_.load() == S::Rust) st = identity_.reset();
    }
    if (st == VIGIL_RS_OK) return;
    if (st != -1) identityFailed(st);
    facade_->resetGame();
}

std::vector<std::string> ServicesDriver::takeAnnouncements() {
    int st = -1;
    std::vector<std::string> out;
    {
        std::shared_lock<std::shared_mutex> lk(rustMu_);
        if (driver_.load() == S::Rust) st = identity_.take(out);
    }
    if (st == VIGIL_RS_OK) return out;
    if (st != -1) identityFailed(st);
    return facade_->takeAnnouncements();
}

void ServicesDriver::stop() {
    int st = -1;
    {
        std::shared_lock<std::shared_mutex> lk(rustMu_);
        if (driver_.load() == S::Rust) st = identity_.stop();
    }
    if (st == VIGIL_RS_OK) return;
    if (st != -1) identityFailed(st);
    facade_->stop();
}

// The Rust service's tap: any thread, under the Rust service's lock. Applies the view to the façade
// and checks it; queues the section for the standby.
void ServicesDriver::onSection(const std::string& event, const std::string& result, const std::string& view) {
    if (retired_.load()) return;
    ++sections_;
    // The harness's listener first: it must count a section before the view shows its effect (a
    // quiescent session waits until the view's queue is empty and every job taken is done).
    if (listener_) listener_(event, result);
    bool apply = false;
    {
        std::lock_guard<std::mutex> q(queueMu_);
        apply = !viewBroken_;   // once broken, the take-over at the next pump replaces the façade's state
    }
    std::string broken;
    if (apply) {
        identity::ViewUpdate u;
        std::uint64_t want = 0;
        if (!decodeView(view, u) || !resultDigest(result, want)) {
            broken = "an unreadable view (" + opOf(event) + ")";
        } else {
            if (corruptView_.exchange(false)) ++u.requests;   // tests: a view that is not the Rust state
            if (ServicesAccess::applyView(*facade_, u) != want) broken = "the view of " + opOf(event) + " is not the Rust state";
        }
    }
    std::lock_guard<std::mutex> q(queueMu_);
    if (!broken.empty() && !viewBroken_) {
        viewBroken_ = true;
        viewReason_ = broken;
    }
    if (apply && broken.empty()) ++viewChecks_;
    // The standby sees every section, whatever happened to the view: it may have to stand in for it.
    if (standbyState_.load() != S::Comparing || tapOverflow_) return;
    if (tapped_.size() >= kTapLimit) {
        tapOverflow_ = true;
        return;
    }
    tapped_.emplace_back(event, result);
}

// ── The standby ──────────────────────────────────────────────────────────────────────────────

bool ServicesDriver::replayPending() {
    std::vector<std::pair<std::string, std::string>> batch;
    bool overflow = false;
    {
        std::lock_guard<std::mutex> q(queueMu_);
        batch.swap(tapped_);
        overflow = tapOverflow_;
    }
    if (standbyState_.load() != S::Comparing || !standby_) return false;
    if (overflow) {
        stopStandby(S::Stopped, "more than " + std::to_string(kTapLimit) + " identity events queued between two pumps");
        return false;
    }
    for (const auto& [event, result] : batch) {
        identity::TapEvent in;
        if (!parseIdentityEvent(event, in)) {
            stopStandby(S::Stopped, "an identity event the C++ standby cannot read (" + opOf(event) + ")");
            return false;
        }
        standbyEvent_.clear();
        standbyResult_.clear();
        try {
            ServicesAccess::replay(*standby_, in);
        } catch (...) {
            stopStandby(S::Stopped, "the C++ standby failed on " + opOf(event));
            return false;
        }
        compareAndRemember(event, standbyResult_.empty() ? std::string("(no result)") : standbyResult_, result);
        if (standbyState_.load() != S::Comparing) return false;
    }
    return true;
}

void ServicesDriver::flush() {
    if (driver_.load() != S::Rust) return;
    const auto t0 = std::chrono::steady_clock::now();
    std::string broken;
    {
        std::lock_guard<std::mutex> q(queueMu_);
        if (viewBroken_) broken = viewReason_;
    }
    if (!broken.empty()) {
        takeOver(broken);
        return;
    }
    int st = VIGIL_RS_OK;
    {
        std::shared_lock<std::shared_mutex> lk(rustMu_);
        st = identity_.status();
    }
    if (st != VIGIL_RS_OK) {
        identityFailed(st);
        return;
    }
    const auto ts = std::chrono::steady_clock::now();
    replayPending();
    const double standbyCost = microsSince(ts);
    // The standby's budget (its replay and comparisons, averaged over a window of pumps).
    if (standbyState_.load() == S::Comparing) {
        costs_.push_back(standbyCost);
        costSum_ += standbyCost;
        if (static_cast<int>(costs_.size()) > kBudgetWindow) {
            costSum_ -= costs_.front();
            costs_.pop_front();
        }
        if (static_cast<int>(costs_.size()) == kBudgetWindow && costSum_ / kBudgetWindow > kBudgetMicros) {
            stopStandby(S::Stopped, "above its cost budget (" + std::to_string(static_cast<int>(costSum_ / kBudgetWindow)) +
                                        " \xC2\xB5s per pump on average)");
        }
    }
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

void ServicesDriver::stopStandby(S::Standby state, const std::string& reason) {
    standbyState_ = state;
    {
        std::lock_guard<std::mutex> il(infoMu_);
        standbyReason_ = reason;
    }
    {
        std::lock_guard<std::mutex> q(queueMu_);
        tapped_.clear();
    }
    log::writef("runtime", "services: the C++ standby %s: %s (the Rust services keep driving)",
                state == S::Different ? "found a difference" : "stopped", reason.c_str());
}

void ServicesDriver::difference(const std::string& event, const std::string& cpp, const std::string& rust) {
    writeReport(event, cpp, rust);
    stopStandby(S::Different, "event " + std::to_string(events_.load() + 1) + " (" + opOf(event) + ") differs");
}

// ── Take-over ────────────────────────────────────────────────────────────────────────────────

void ServicesDriver::takeOver(const std::string& reason) {
    std::unique_lock<std::shared_mutex> lk(rustMu_);
    if (driver_.load() != S::Rust) return;
    retired_ = true;
    // No section runs after this returns, and the worker sends nothing more to the tap; a request in
    // flight completes against the abandoned Rust state (its job is queued again below).
    identity_.abandon();
    utilities_.destroy();
    bool broken = false;
    {
        std::lock_guard<std::mutex> q(queueMu_);
        broken = viewBroken_;
    }
    if (broken) {
        // The façade's copy is not the Rust state: continue from the standby's if it agrees (after
        // replaying what it has not seen yet), else from nothing (players are observed again).
        const bool agreeing = standbyState_.load() == S::Comparing && replayPending();
        ServicesAccess::copyState(*facade_, agreeing ? standby_.get() : nullptr);
    }
    ServicesAccess::takeOver(*facade_);
    driver_ = S::TookOver;
    standbyState_ = S::Off;
    standby_.reset();
    {
        std::lock_guard<std::mutex> il(infoMu_);
        reason_ = reason;
    }
    log::writef("runtime", "services: the C++ services took over from Rust: %s", reason.c_str());
}

// ── Report, status ───────────────────────────────────────────────────────────────────────────

void ServicesDriver::writeReport(const std::string& event, const std::string& cpp, const std::string& rust) {
    std::lock_guard<std::mutex> il(infoMu_);
    if (reportDir_.empty()) return;
    std::error_code ec;
    std::filesystem::create_directories(reportDir_, ec);
    char stamp[32];
    const std::time_t now = std::time(nullptr);
    std::tm tmv{};
    localtime_s(&tmv, &now);
    std::strftime(stamp, sizeof stamp, "%Y%m%d-%H%M%S", &tmv);
    const std::filesystem::path file = std::filesystem::path(reportDir_) / (std::string("services-difference-") + stamp + ".txt");
    std::ofstream out(file, std::ios::binary | std::ios::trunc);
    if (!out) return;
    out << "Vigil services: difference report (RUST_PLAN P7A, the services switch; docs/LIVE_VALIDATION.md L24)\n";
    out << "Vigil " << VIGIL_VERSION_STRING << " (build " << VIGIL_BUILD_ID << ") \xC2\xB7 " << utilities_.buildInfo() << "\n";
    out << "Driving: the Rust services. Beside them: the C++ standby (which stops comparing now; Rust keeps driving).\n";
    out << "Contains chat lines and player names: send it privately. The Bordic key is masked.\n";
    out << "Results compared before this one: " << events_.load() << "\n\n";
    out << "event:  " << maskSecrets(event) << "\n";
    out << "C++:    " << maskSecrets(cpp) << "\n";
    out << "Rust:   " << maskSecrets(rust) << "\n\n";
    out << "[the last comparisons: event / C++ result / Rust result]\n";
    for (const auto& [e, c, r] : recent_) out << maskSecrets(e) << "\n  " << maskSecrets(c) << "\n  " << maskSecrets(r) << "\n";
    reportPath_ = file.string();
}

ServicesDriverStatus ServicesDriver::status() const {
    S s;
    s.driver = static_cast<S::Driver>(driver_.load());
    s.standby = static_cast<S::Standby>(standbyState_.load());
    s.events = events_.load();
    s.requests = requests_.load();
    s.rustCalls = rustCalls_.load();
    s.sections = sections_.load();
    s.viewChecks = viewChecks_.load();
    {
        std::lock_guard<std::mutex> il(infoMu_);
        s.reason = reason_;
        s.standbyReason = standbyReason_;
        s.reportPath = reportPath_;
        s.avgMicros = pumpAverage_;
        s.peakMicros = peak_;
    }
    s.buildInfo = utilities_.buildInfo();
    s.abi = utilities_.abi();
    return s;
}

}  // namespace vigil::shadow
