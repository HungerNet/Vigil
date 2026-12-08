#pragma once
// Vigil — the Rust services drive Vigil's utilities and identity tools (RUST_PLAN.md P7A;
// P7A_COMPLETION_PLAN.md §3.4). Since the P7A completion they are the only implementation.
//
// * Utilities: every call UtilitiesRuntime makes goes through a client (services_script.h) to call():
//   one services-script event, answered by the Rust services (vigil_rs_services_run).
// * Identity: identity::Service::instance() is a façade whose changing calls come here and go to the
//   threaded Rust identity service (rust_identity.h; this process's HTTPS transport is its fetcher).
//   Every section the Rust service runs reaches onSection() (any thread, under the Rust lock) with its
//   view, which is applied to the façade — what the UI reads — and checked against the section's
//   digest.
//
// A Rust failure (a caught panic or refusal in a call, a panic on the Rust worker, a view that does not
// match, a result a client cannot read) restarts fresh Rust services once per game start; a second
// failure stops them (idle answers, no requests) until the game restarts.

#include "rust_identity.h"
#include "rust_services.h"
#include "services_script.h"

#include <atomic>
#include <cstdint>
#include <functional>
#include <mutex>
#include <shared_mutex>
#include <string>
#include <vector>

namespace vigil::shadow {

struct ServicesDriverStatus {
    enum State { Unavailable, Running, Restarted, Stopped };
    State state = Unavailable;
    std::string reason;          // why it restarted, stopped or is unavailable
    unsigned restarts = 0;
    std::uint64_t calls = 0;     // utility calls the Rust services answered
    std::uint64_t sections = 0;  // identity sections the Rust service ran
    std::uint64_t viewChecks = 0;   // sections whose view was applied and checked
    std::uint64_t requests = 0;  // identity requests (sections that began one)
    double avgMicros = 0.0, peakMicros = 0.0;   // per pump: the utility calls and the pump's checks
    std::string buildInfo;
    std::uint32_t abi = 0;
};

class ServicesDriver : public ServicesCaller, public identity::Driver {
public:
    static constexpr unsigned kMaxRestarts = 1;   // per game start (P5 completion's engine rule)

    ServicesDriver() = default;
    // Never touches the Rust services (P7_PLAN.md §3.7, B7): in the DLL this runs at process exit,
    // when a thread ExitProcess ended may hold a Rust lock. Orderly owners call shutdown() first.
    ~ServicesDriver() override;
    ServicesDriver(const ServicesDriver&) = delete;
    ServicesDriver& operator=(const ServicesDriver&) = delete;

    // Starts the Rust services and makes them drive `facade` (the DLL: identity::Service::instance()).
    // False: they could not start (Unavailable; status says why): the utilities answer idle and the
    // façade's calls do nothing.
    bool start(identity::Service* facade, IdentityHooks hooks);
    // An orderly end: the façade forgets the driver, the Rust worker is joined.
    void shutdown();
    // The Minecraft thread, once per pump: the Rust services' health (a worker panic, a broken view).
    void flush();
    ServicesDriverStatus status() const;
    bool live() const;   // Running or Restarted

    // ServicesCaller: the clients call through this.
    std::string call(const std::string& event) override;
    void unreadable(const std::string& event, const std::string& result) override;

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
    void corruptNextViewForTests() { corruptView_ = true; }   // a view that is not the Rust state
    RustServices& utilitiesForTests() { return utilities_; }
    RustIdentity& identityForTests() { return identity_; }

private:
    // Under rustMu_ (exclusive): creates both Rust handles and gives the façade the identity service's
    // full view, checked. False: `why` says what failed (nothing is left half started).
    bool startLocked(std::string& why);
    // A failure seen on generation `gen`: restart (once) or stop. A failure of an older generation was
    // already handled.
    void fail(std::uint64_t gen, const std::string& reason);
    void onSection(const std::string& event, const std::string& result, const std::string& view);
    void account(double micros);

    // Who drives and the Rust handles' lifetime: calls into Rust take it shared, a restart or the end
    // exclusively (never while the same thread holds it).
    mutable std::shared_mutex rustMu_;
    std::atomic<int> state_{ServicesDriverStatus::Unavailable};
    std::uint64_t gen_ = 0;   // under rustMu_: which Rust services the current handles are
    unsigned restarts_ = 0;
    RustServices utilities_;
    RustIdentity identity_;
    identity::Service* facade_ = nullptr;
    IdentityHooks hooks_;     // the host's hooks, for a restart (the tap is the driver's own)

    // The view's state (from any thread, under the Rust lock).
    mutable std::mutex viewMu_;
    bool viewBroken_ = false;
    std::string viewReason_;

    // Reasons and costs (read by status()).
    mutable std::mutex infoMu_;
    std::string reason_;
    double peak_ = 0.0, pumpAverage_ = 0.0;
    std::uint64_t pumpCount_ = 0;
    double pumpMicros_ = 0.0;   // this pump so far (the utility calls and flush: the Minecraft thread)

    std::atomic<std::uint64_t> calls_{0}, sections_{0}, viewChecks_{0}, requests_{0};
    std::atomic<bool> corruptView_{false};
    std::atomic<bool> retired_{false};   // shut down: the final stop's section reaches nobody
    std::function<void(const std::string&, const std::string&)> listener_;
};

}  // namespace vigil::shadow
