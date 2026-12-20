#pragma once
// Vigil — the Rust services behind the C ABI (vigil_runtime.lib, since ABI 3; RUST_PLAN.md P6, P7A): the
// utilities run here, one script event per call (services_driver.h).
//
// create() checks the library (ABI version, layout, panic policy) like RustEngine::create. run()
// hands a services script to Rust and takes back one result line per event; a refused script changed
// nothing; a caught panic poisons the handle (every later call fails without touching it).

#include <cstdint>
#include <string>

struct VigilRsServices;

namespace vigil::shadow {

class RustServices {
public:
    RustServices() = default;
    ~RustServices();
    RustServices(const RustServices&) = delete;
    RustServices& operator=(const RustServices&) = delete;

    bool create();
    void destroy();
    bool exists() const { return handle_ != nullptr; }
    std::uint32_t abi() const { return abi_; }
    const std::string& buildInfo() const { return buildInfo_; }
    const std::string& failure() const { return failure_; }
    bool panicked() const { return panicked_; }

    bool run(const std::string& script, std::string& results);
    bool selftestPanic();   // tests only

private:
    bool check(int status, const char* what);
    VigilRsServices* handle_ = nullptr;
    std::uint32_t abi_ = 0;
    std::string buildInfo_;
    std::string failure_;
    bool panicked_ = false;
};

}  // namespace vigil::shadow
