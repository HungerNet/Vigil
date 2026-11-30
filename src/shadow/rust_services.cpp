#include "rust_services.h"

#include "rust_engine.h"
#include "vigil_rs.h"

#include <algorithm>

namespace vigil::shadow {

RustServices::~RustServices() { destroy(); }

void RustServices::destroy() {
    if (handle_) vigil_rs_services_free(handle_);
    handle_ = nullptr;
}

bool RustServices::check(int st, const char* what) {
    if (st == VIGIL_RS_OK) return true;
    std::string msg;
    if (handle_) {
        msg.assign(512, '\0');
        const std::size_t n = vigil_rs_services_message(handle_, reinterpret_cast<std::uint8_t*>(msg.data()), msg.size());
        msg.resize(std::min(n, msg.size()));
    }
    if (st == VIGIL_RS_PANICKED || st == VIGIL_RS_POISONED) {
        panicked_ = true;
        failure_ = std::string("the Rust services panicked in ") + what + " (caught; the game is unaffected): " + msg;
    } else {
        failure_ = std::string("the Rust services refused ") + what + ": " + msg;
    }
    return false;
}

bool RustServices::create() {
    destroy();
    failure_.clear();
    panicked_ = false;
    if (!checkRustLibrary(failure_, abi_, buildInfo_)) return false;
    if (!check(vigil_rs_services_new(&handle_), "their creation") || !handle_) {
        if (failure_.empty()) failure_ = "the Rust services could not be created";
        return false;
    }
    return true;
}

bool RustServices::run(const std::string& script, std::string& results) {
    results.clear();
    VigilRsBuffer buf{};
    const VigilRsStr s{reinterpret_cast<const std::uint8_t*>(script.data()), script.size()};
    const int st = vigil_rs_services_run(handle_, s, &buf);
    if (buf.ptr) results.assign(reinterpret_cast<const char*>(buf.ptr), buf.len);
    vigil_rs_buffer_free(buf);
    return check(st, "a services script");
}

bool RustServices::selftestPanic() { return check(vigil_rs_services_selftest_panic(handle_), "a self-test"); }

}  // namespace vigil::shadow
