#pragma once
// Vigil — the Rust identity service behind the C ABI (vigil_runtime.lib, ABI 4; RUST_PLAN.md P7A,
// P7_PLAN.md §3.3).
//
// The threaded Rust service calls back into the host: the settings a section reads, the transport,
// the "identity" log, the clock, and a tap that receives every section (its services-script event,
// result and view lines). The callbacks run on any thread — the game's, the UI's, the Rust worker's —
// and never let an exception reach Rust. The hooks live at a stable address for as long as the Rust
// side may call them: after abandon() (a free that does not wait for a request in flight) they are
// kept until the process ends.

#include "../identity/identity.h"

#include <cstdint>
#include <functional>
#include <string>
#include <vector>

struct VigilRsIdentity;

namespace vigil::shadow {

struct IdentityHooks {
    std::function<identity::Config()> config;        // the settings a section reads
    identity::Fetch fetch;                           // the transport (empty: every request fails)
    std::function<void(const std::string&)> log;     // an "identity" log line
    std::function<double()> clock;                   // empty: Rust's system clock (the C++ wall clock's twin)
    std::function<void(const std::string& event, const std::string& result, const std::string& view)> tap;
    unsigned pauseMs = 150;                          // between jobs
};

struct IdentityContext;

class RustIdentity {
public:
    RustIdentity() = default;
    ~RustIdentity();   // an orderly end: stop (joins) and free, if still alive
    RustIdentity(const RustIdentity&) = delete;
    RustIdentity& operator=(const RustIdentity&) = delete;

    bool create(IdentityHooks hooks);   // checks nothing itself: RustServices::create checked the library
    bool exists() const { return handle_ != nullptr; }
    const std::string& failure() const { return failure_; }

    // VIGIL_RS_* statuses; on failure, failure() says why.
    int observe(const std::string& key, const std::string& name, const std::string& uuid, const std::string& textures);
    int request(const std::string& key);
    int chat(const std::string& line);
    int reset();
    int stop();   // joins the worker
    int take(std::vector<std::string>& out);
    int view(std::string& out);
    int digest(std::uint64_t& out);
    int status();
    int selftestPanic(unsigned place);   // tests only

    // A restart after a failure: frees the handle without waiting for the worker (a request may be in
    // flight for seconds; once this returns the tap is never called again). The hooks are kept (leaked)
    // because the worker may still call `fetch` and `log`.
    void abandon();
    // Process exit: forgets the handle without touching it (a thread ExitProcess ended may hold its lock).
    void leak();
    // An orderly end: stop, free, release the hooks.
    void destroy();

private:
    int check(int status, const char* what);
    VigilRsIdentity* handle_ = nullptr;
    IdentityContext* ctx_ = nullptr;
    std::string failure_;
};

}  // namespace vigil::shadow
