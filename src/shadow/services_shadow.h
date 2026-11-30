#pragma once
// Vigil — the Rust services beside the C++ services (RUST_PLAN.md P6, §6.3; P6_PLAN.md §3.4).
//
// The C++ services drive Vigil. This shadow receives every event they process — each call
// UtilitiesRuntime makes on its utility objects (through the mirrors of services_script.h, on the
// Minecraft thread) and each section the identity service runs under its mutex (through a tap, on any
// thread) — with the C++ result of each. Once per pump, flush() runs the pump's events through the
// Rust services in one call and requires the Rust results to equal the C++ results line for line.
//
// It never changes what the C++ services do, sends no request (the identity events carry the C++
// service's requests and responses; Rust must ask for the same URLs) and writes no file except a
// difference report. On the first difference it stops comparing (the states no longer agree) and
// writes shadow/services-difference-<time>.txt (chat lines and names — private; the Bordic key is
// masked). A caught Rust panic, a refused chunk, a tap overflow or a cost above budget stops it with
// the reason; nothing else is affected.

#include "rust_services.h"
#include "services_script.h"

#include <cstdint>
#include <deque>
#include <mutex>
#include <string>
#include <utility>
#include <vector>

namespace vigil::shadow {

struct ServicesShadowStatus {
    enum State { Off, Running, Different, Stopped, Unavailable };
    State state = Off;
    std::string reason;          // why it stopped or is unavailable; the difference, without names
    std::string reportPath;      // the difference report, if one was written
    std::uint64_t events = 0;    // events compared
    std::uint64_t requests = 0;  // identity requests compared (their URLs)
    std::uint64_t chunks = 0;    // Rust calls
    double avgMicros = 0.0, peakMicros = 0.0;   // per flush, the shadow's whole cost
    std::string buildInfo;
    std::uint32_t abi = 0;
};

class ServicesShadow : public ServicesRecorder {
public:
    // Budget (P6_PLAN.md §3.4): the average flush over a window of this many flushes.
    static constexpr double kBudgetMicros = 1000.0;
    static constexpr int kBudgetWindow = 200;
    static constexpr std::size_t kTapLimit = 4096;

    ~ServicesShadow() override;

    // Creates the Rust services and installs the tap on `service` (the DLL: identity::Service::instance()).
    // `enabled` false: Off, nothing installed. `reportDirectory` empty: no report file.
    void start(bool enabled, identity::Service* service, const std::string& reportDirectory);
    // Removes the tap; the shadow is Off. Call before the service goes away while either is still
    // used (the destructor does not touch the service: see services_shadow.cpp).
    void stop();

    bool recording() const override { return state_ == ServicesShadowStatus::Running; }
    void record(std::string event, std::string result) override;   // the Minecraft thread
    void flush();                                                     // the Minecraft thread, once per pump

    ServicesShadowStatus status() const;

    // Tests: the next C++ result line recorded is altered (as a Rust-side difference would look).
    void corruptNextResultForTests() { corruptNext_ = true; }
    RustServices& rustForTests() { return rust_; }

private:
    void onTap(const identity::TapEvent& e, const identity::Service& s);
    void halt(ServicesShadowStatus::State state, const std::string& reason);
    void writeReport(const std::string& chunk, const std::vector<std::string>& expected, const std::string& actual, std::size_t at);

    ServicesShadowStatus::State state_ = ServicesShadowStatus::Off;
    std::string reason_, reportPath_, reportDir_;
    identity::Service* service_ = nullptr;
    RustServices rust_;
    std::vector<std::pair<std::string, std::string>> pending_;   // this pump's utility events
    mutable std::mutex tapMu_;                                    // the identity events, from any thread
    std::vector<std::pair<std::string, std::string>> tapped_;
    bool tapOverflow_ = false;
    bool corruptNext_ = false;
    std::uint64_t events_ = 0, requests_ = 0, chunks_ = 0;
    std::deque<double> costs_;
    double costSum_ = 0.0, peak_ = 0.0;
};

}  // namespace vigil::shadow
