#pragma once
// Vigil — the services switch (RUST_PLAN.md P7A, P7_PLAN.md §3): the Rust services drive, the C++
// services stand by.
//
// * Utilities: every call UtilitiesRuntime makes on its three objects (and the two functions) goes
//   through a mirror (services_script.h) to drive(): the Rust services answer it, the mirror returns
//   the Rust values. With the standby on, the C++ object ran the same call first and its result line
//   must equal Rust's (results include the state digest).
// * Identity: identity::Service::instance() becomes a façade whose changing calls come here and go to
//   the threaded Rust identity service (rust_identity.h; the C++ transport is its fetcher). Every
//   section the Rust service runs reaches onSection() (any thread, under the Rust lock) with its view:
//   applied to the façade — what the UI reads — and checked against the section's digest. With the
//   standby on, the section is queued and, once per pump, replayed by a C++ identity service in replay
//   mode and compared.
//
// A difference: a report (shadow/services-difference-<time>.txt; the Bordic key masked), the standby
// stops comparing, the Rust services keep driving (RUST_PLAN §6.3, the P5 rule). A Rust failure (a
// caught panic or refusal in a call, a panic on the Rust worker, a view that does not match): the C++
// services take over — the façade continues from the Rust state (from the standby's if the view broke),
// the job in flight queued again; the utility objects continue from their standby state.

#include "rust_identity.h"
#include "rust_services.h"
#include "services_script.h"

#include <atomic>
#include <cstdint>
#include <deque>
#include <functional>
#include <memory>
#include <mutex>
#include <shared_mutex>
#include <string>
#include <tuple>
#include <utility>
#include <vector>

namespace vigil::shadow {

struct ServicesDriverStatus {
    enum Driver { Unavailable, Rust, TookOver };   // Unavailable: the Rust services could not start
    enum Standby { Off, Comparing, Different, Stopped };
    Driver driver = Unavailable;
    Standby standby = Off;
    std::string reason;          // why the C++ services took over, or why Rust could not start
    std::string standbyReason;   // why the standby stopped; the difference (without names)
    std::string reportPath;
    std::uint64_t events = 0;    // results compared with the standby (utility calls and identity sections)
    std::uint64_t requests = 0;  // identity requests compared (their URLs)
    std::uint64_t rustCalls = 0; // utility calls the Rust services answered
    std::uint64_t sections = 0;  // identity sections the Rust service ran, each view checked
    std::uint64_t viewChecks = 0;
    double avgMicros = 0.0, peakMicros = 0.0;   // per pump: the driver's whole cost (Rust calls, standby)
    std::string buildInfo;
    std::uint32_t abi = 0;
};

class ServicesDriver : public ServicesRecorder, public identity::Driver {
public:
    // The standby's budget (P7_PLAN.md §3.6): its average cost over a window of pumps.
    static constexpr double kBudgetMicros = 1000.0;
    static constexpr int kBudgetWindow = 200;
    static constexpr std::size_t kTapLimit = 4096;

    ServicesDriver() = default;
    // Never touches the Rust services (P7_PLAN.md §3.7, B7): in the DLL this runs at process exit,
    // when a thread ExitProcess ended may hold a Rust lock. Orderly owners call shutdown() first.
    ~ServicesDriver() override;
    ServicesDriver(const ServicesDriver&) = delete;
    ServicesDriver& operator=(const ServicesDriver&) = delete;

    // Starts the Rust services and makes them drive `facade` (the DLL: identity::Service::instance()).
    // `standby` false: no C++ beside them. False: they could not start (status says why; nothing was
    // changed — the C++ services drive).
    bool start(bool standby, identity::Service* facade, const std::string& reportDirectory, IdentityHooks hooks);
    // An orderly end: the façade forgets the driver, the Rust worker is joined.
    void shutdown();
    // The Minecraft thread, once per pump: the Rust services' health, the standby's replay.
    void flush();
    ServicesDriverStatus status() const;

    // ServicesRecorder: the mirrors drive through this.
    bool recording() const override { return false; }
    void record(std::string, std::string) override {}
    bool driving() const override;
    bool standby() const override;
    std::string drive(const std::string& event, const std::string& cppResult) override;
    void failed(const std::string& why) override;

    // identity::Driver: the façade's changing calls.
    void observe(const std::string& key, const std::string& name, const std::string& uuid, const std::string& texturesBase64) override;
    void requestSkinLookup(const std::string& key) override;
    void onChatLine(const std::string& cleanLine) override;
    void resetGame() override;
    std::vector<std::string> takeAnnouncements() override;
    void stop() override;

    // Tests and the offline harness: every section the Rust identity service runs, in order (called in
    // the tap, before the view is applied; set before start()).
    void setListenerForTests(std::function<void(const std::string& event, const std::string& result)> f) { listener_ = std::move(f); }
    void corruptNextRustResultForTests() { corruptRust_ = true; }   // a valid result with another digest
    void corruptNextViewForTests() { corruptView_ = true; }
    RustServices& utilitiesForTests() { return utilities_; }
    RustIdentity& identityForTests() { return identity_; }
    const identity::Service* standbyForTests() const { return standby_.get(); }

private:
    void onSection(const std::string& event, const std::string& result, const std::string& view);
    void takeOver(const std::string& reason);
    void identityFailed(int status);
    void compareAndRemember(const std::string& event, const std::string& cpp, const std::string& rust);
    void difference(const std::string& event, const std::string& cpp, const std::string& rust);
    void stopStandby(ServicesDriverStatus::Standby state, const std::string& reason);
    bool replayPending();   // false: the standby stopped or found a difference
    void writeReport(const std::string& event, const std::string& cpp, const std::string& rust);
    void account(double micros);

    // Who drives; guarded for the Rust handles' lifetime: calls into Rust take it shared, a take-over
    // exclusively (and never while a call holds it on the same thread).
    mutable std::shared_mutex rustMu_;
    std::atomic<int> driver_{ServicesDriverStatus::Unavailable};
    std::atomic<int> standbyState_{ServicesDriverStatus::Off};
    std::atomic<bool> retired_{false};
    RustServices utilities_;
    RustIdentity identity_;
    identity::Service* facade_ = nullptr;
    std::unique_ptr<identity::Service> standby_;   // replay mode
    std::string standbyEvent_, standbyResult_;     // what the standby's tap formatted last

    // The identity sections waiting for the standby, and the view's state (from any thread).
    mutable std::mutex queueMu_;
    std::vector<std::pair<std::string, std::string>> tapped_;
    bool tapOverflow_ = false;
    bool viewBroken_ = false;
    std::string viewReason_;

    // Reasons, the report (the Minecraft thread; read by status()).
    mutable std::mutex infoMu_;
    std::string reason_, standbyReason_, reportPath_, reportDir_;
    std::deque<std::tuple<std::string, std::string, std::string>> recent_;   // the last comparisons

    std::atomic<std::uint64_t> events_{0}, requests_{0}, rustCalls_{0}, sections_{0}, viewChecks_{0};
    std::atomic<bool> corruptRust_{false}, corruptView_{false};
    std::function<void(const std::string&, const std::string&)> listener_;
    double pumpMicros_ = 0.0;                     // this pump so far (the Minecraft thread)
    std::deque<double> costs_;                    // the standby's cost per pump (its budget window)
    double costSum_ = 0.0;
    double peak_ = 0.0, pumpAverage_ = 0.0;       // the whole pump cost (under infoMu_)
    std::uint64_t pumpCount_ = 0;
};

}  // namespace vigil::shadow
