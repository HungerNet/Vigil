#include "services_shadow.h"

#include "../core/log.h"
#include "core/version.h"

#include <chrono>
#include <ctime>
#include <filesystem>
#include <fstream>

namespace vigil::shadow {

namespace {

double microsSince(std::chrono::steady_clock::time_point t0) {
    return std::chrono::duration<double, std::micro>(std::chrono::steady_clock::now() - t0).count();
}

std::vector<std::string> lines(const std::string& s) {
    std::vector<std::string> out;
    std::size_t a = 0;
    while (a < s.size()) {
        std::size_t b = s.find('\n', a);
        if (b == std::string::npos) b = s.size();
        out.push_back(s.substr(a, b - a));
        a = b + 1;
    }
    return out;
}

std::string opOf(const std::string& line) { return line.substr(0, line.find(' ')); }

}  // namespace

// Never touches the service: in the DLL both are function-local statics and the identity service,
// constructed later, is destroyed first; at that point ExitProcess has already ended every other
// thread, so the tap it holds is never called again. Owners that outlive it call stop() first.
ServicesShadow::~ServicesShadow() = default;

void ServicesShadow::start(bool enabled, identity::Service* service, const std::string& reportDirectory) {
    stop();
    reportDir_ = reportDirectory;
    reason_.clear();
    reportPath_.clear();
    events_ = requests_ = chunks_ = 0;
    costs_.clear();
    costSum_ = peak_ = 0.0;
    pending_.clear();
    {
        std::lock_guard<std::mutex> lk(tapMu_);
        tapped_.clear();
        tapOverflow_ = false;
    }
    if (!enabled) {
        state_ = ServicesShadowStatus::Off;
        reason_ = "switched off (diagnostics.servicesShadow)";
        return;
    }
    if (!rust_.create()) {
        state_ = ServicesShadowStatus::Unavailable;
        reason_ = rust_.failure();
        log::writef("runtime", "services shadow unavailable: %s", reason_.c_str());
        return;
    }
    service_ = service;
    state_ = ServicesShadowStatus::Running;
    if (service_) service_->setTap([this](const identity::TapEvent& e, const identity::Service& s) { onTap(e, s); });
    log::writef("runtime", "services shadow started (%s)", rust_.buildInfo().c_str());
}

void ServicesShadow::stop() {
    if (service_) service_->setTap(nullptr);
    service_ = nullptr;
    if (state_ == ServicesShadowStatus::Running) state_ = ServicesShadowStatus::Off;
}

void ServicesShadow::halt(ServicesShadowStatus::State state, const std::string& reason) {
    if (service_) service_->setTap(nullptr);
    service_ = nullptr;
    state_ = state;
    reason_ = reason;
    pending_.clear();
    rust_.destroy();
    log::writef("runtime", "services shadow %s: %s", state == ServicesShadowStatus::Different ? "found a difference" : "stopped",
                reason.c_str());
}

void ServicesShadow::record(std::string event, std::string result) {
    if (state_ != ServicesShadowStatus::Running) return;
    if (corruptNext_) {
        corruptNext_ = false;
        result += "!";
    }
    pending_.emplace_back(std::move(event), std::move(result));
}

void ServicesShadow::onTap(const identity::TapEvent& e, const identity::Service& s) {
    std::string event, result;
    identityLines(e, s, event, result);
    std::lock_guard<std::mutex> lk(tapMu_);
    if (tapOverflow_) return;
    if (tapped_.size() >= kTapLimit) {
        tapOverflow_ = true;
        return;
    }
    tapped_.emplace_back(std::move(event), std::move(result));
}

void ServicesShadow::flush() {
    if (state_ != ServicesShadowStatus::Running) return;
    const auto t0 = std::chrono::steady_clock::now();
    std::vector<std::pair<std::string, std::string>> batch;
    batch.swap(pending_);
    bool overflow = false;
    {
        std::lock_guard<std::mutex> lk(tapMu_);
        overflow = tapOverflow_;
        for (auto& p : tapped_) batch.push_back(std::move(p));
        tapped_.clear();
    }
    if (overflow) {
        halt(ServicesShadowStatus::Stopped, "more than " + std::to_string(kTapLimit) + " identity events queued between two pumps");
        return;
    }
    if (batch.empty()) return;
    std::string chunk;
    std::vector<std::string> expected;
    expected.reserve(batch.size());
    for (auto& [event, result] : batch) {
        chunk += event;
        chunk += '\n';
        expected.push_back(std::move(result));
    }
    std::string results;
    if (!rust_.run(chunk, results)) {
        halt(ServicesShadowStatus::Stopped, rust_.failure());
        return;
    }
    ++chunks_;
    const std::vector<std::string> got = lines(results);
    for (std::size_t i = 0; i < expected.size(); ++i) {
        const std::string actual = i < got.size() ? got[i] : std::string("(no result)");
        if (actual != expected[i]) {
            events_ += i;
            writeReport(chunk, expected, results, i);
            halt(ServicesShadowStatus::Different, "event " + std::to_string(events_ + 1) + " (" + opOf(expected[i]) + ") differs");
            return;
        }
        if (expected[i].rfind("id.begin ", 0) == 0) ++requests_;
    }
    if (got.size() != expected.size()) {
        writeReport(chunk, expected, results, expected.size());
        halt(ServicesShadowStatus::Different, "the Rust services returned " + std::to_string(got.size()) + " results for " +
                                                  std::to_string(expected.size()) + " events");
        return;
    }
    events_ += expected.size();
    const double cost = microsSince(t0);
    costs_.push_back(cost);
    costSum_ += cost;
    if (cost > peak_) peak_ = cost;
    if (static_cast<int>(costs_.size()) > kBudgetWindow) {
        costSum_ -= costs_.front();
        costs_.pop_front();
    }
    if (static_cast<int>(costs_.size()) == kBudgetWindow && costSum_ / kBudgetWindow > kBudgetMicros) {
        halt(ServicesShadowStatus::Stopped, "above its cost budget (" + std::to_string(static_cast<int>(costSum_ / kBudgetWindow)) +
                                                " \xC2\xB5s per pump on average)");
    }
}

void ServicesShadow::writeReport(const std::string& chunk, const std::vector<std::string>& expected, const std::string& actual,
                                 std::size_t at) {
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
    const std::vector<std::string> events = lines(chunk), got = lines(actual);
    out << "Vigil services shadow: difference report (RUST_PLAN P6; docs/LIVE_VALIDATION.md L23)\n";
    out << "Vigil " << VIGIL_VERSION_STRING << " (build " << VIGIL_BUILD_ID << ") \xC2\xB7 " << rust_.buildInfo() << "\n";
    out << "Contains chat lines and player names: send it privately. The Bordic key is masked.\n";
    out << "Events compared before this chunk: " << events_ - at << "; first differing event in the chunk: " << at + 1 << "\n\n";
    if (at < expected.size()) {
        out << "event:  " << maskSecrets(at < events.size() ? events[at] : std::string()) << "\n";
        out << "C++:    " << maskSecrets(expected[at]) << "\n";
        out << "Rust:   " << maskSecrets(at < got.size() ? got[at] : std::string("(no result)")) << "\n\n";
    }
    out << "[chunk: event / C++ result / Rust result]\n";
    for (std::size_t i = 0; i < events.size(); ++i) {
        out << maskSecrets(events[i]) << "\n  " << (i < expected.size() ? maskSecrets(expected[i]) : std::string()) << "\n  "
            << (i < got.size() ? maskSecrets(got[i]) : std::string("(no result)")) << "\n";
    }
    reportPath_ = file.string();
}

ServicesShadowStatus ServicesShadow::status() const {
    ServicesShadowStatus s;
    s.state = state_;
    s.reason = reason_;
    s.reportPath = reportPath_;
    s.events = events_;
    s.requests = requests_;
    s.chunks = chunks_;
    s.avgMicros = costs_.empty() ? 0.0 : costSum_ / static_cast<double>(costs_.size());
    s.peakMicros = peak_;
    s.buildInfo = rust_.buildInfo();
    s.abi = rust_.abi();
    return s;
}

}  // namespace vigil::shadow
