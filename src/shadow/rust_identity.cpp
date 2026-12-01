#include "rust_identity.h"

#include "vigil_rs.h"

#include <algorithm>
#include <cstring>

namespace vigil::shadow {

struct IdentityContext {
    IdentityHooks hooks;
};

namespace {

VigilRsStr str(const std::string& s) { return {reinterpret_cast<const std::uint8_t*>(s.data()), s.size()}; }

std::string text(VigilRsStr s) { return s.len && s.ptr ? std::string(reinterpret_cast<const char*>(s.ptr), s.len) : std::string(); }

// The callbacks. Called by Rust from any thread; nothing may unwind out of them.
void onConfig(void* c, VigilRsIdentityConfigOut* out) {
    try {
        const auto* x = static_cast<IdentityContext*>(c);
        const identity::Config cfg = x->hooks.config ? x->hooks.config() : identity::Config{};
        vigil_rs_identity_config_put(out, cfg.skinDenick, cfg.autoLookup, cfg.numberDenick, cfg.announce, str(cfg.bordicKey));
    } catch (...) {
        vigil_rs_identity_config_put(out, 0, 0, 0, 0, VigilRsStr{nullptr, 0});
    }
}

void onFetch(void* c, VigilRsStr url, VigilRsFetchOut* out) {
    try {
        const auto* x = static_cast<IdentityContext*>(c);
        int status = 0;
        std::string body, error;
        bool ok = false;
        if (x->hooks.fetch) ok = x->hooks.fetch(text(url), status, body, error);
        else error = "no transport";
        vigil_rs_fetch_put(out, ok ? 1 : 0, status, str(body), str(error));
    } catch (...) {
        static const std::string why = "the transport failed";
        vigil_rs_fetch_put(out, 0, 0, VigilRsStr{nullptr, 0}, str(why));
    }
}

void onLog(void* c, VigilRsStr line) {
    try {
        const auto* x = static_cast<IdentityContext*>(c);
        if (x->hooks.log) x->hooks.log(text(line));
    } catch (...) {
    }
}

void onTap(void* c, VigilRsStr event, VigilRsStr result, VigilRsStr view) {
    try {
        const auto* x = static_cast<IdentityContext*>(c);
        if (x->hooks.tap) x->hooks.tap(text(event), text(result), text(view));
    } catch (...) {
    }
}

double onClock(void* c) {
    try {
        return static_cast<IdentityContext*>(c)->hooks.clock();
    } catch (...) {
        return 0.0;
    }
}

}  // namespace

RustIdentity::~RustIdentity() { destroy(); }

int RustIdentity::check(int st, const char* what) {
    if (st == VIGIL_RS_OK) return st;
    std::string msg;
    if (handle_) {
        msg.assign(512, '\0');
        const std::size_t n = vigil_rs_identity_message(handle_, reinterpret_cast<std::uint8_t*>(msg.data()), msg.size());
        msg.resize(std::min(n, msg.size()));
    }
    if (st == VIGIL_RS_PANICKED || st == VIGIL_RS_POISONED) {
        failure_ = std::string("the Rust identity service panicked in ") + what + " (caught; the game is unaffected): " + msg;
    } else {
        failure_ = std::string("the Rust identity service refused ") + what + ": " + msg;
    }
    return st;
}

bool RustIdentity::create(IdentityHooks hooks) {
    destroy();
    failure_.clear();
    ctx_ = new IdentityContext{std::move(hooks)};
    VigilRsIdentityHost host{};
    host.context = ctx_;
    host.config = &onConfig;
    host.fetch = &onFetch;
    host.log = &onLog;
    host.tap = ctx_->hooks.tap ? &onTap : nullptr;
    host.clock = ctx_->hooks.clock ? &onClock : nullptr;
    host.pause_ms = ctx_->hooks.pauseMs;
    if (check(vigil_rs_identity_new(&host, &handle_), "its creation") != VIGIL_RS_OK || !handle_) {
        if (failure_.empty()) failure_ = "the Rust identity service could not be created";
        delete ctx_;
        ctx_ = nullptr;
        handle_ = nullptr;
        return false;
    }
    return true;
}

int RustIdentity::observe(const std::string& key, const std::string& name, const std::string& uuid, const std::string& textures) {
    return check(vigil_rs_identity_observe(handle_, str(key), str(name), str(uuid), str(textures)), "a player");
}

int RustIdentity::request(const std::string& key) { return check(vigil_rs_identity_request(handle_, str(key)), "a lookup request"); }

int RustIdentity::chat(const std::string& line) { return check(vigil_rs_identity_chat(handle_, str(line)), "a chat line"); }

int RustIdentity::reset() { return check(vigil_rs_identity_reset(handle_), "a new game"); }

int RustIdentity::stop() { return check(vigil_rs_identity_stop(handle_), "a stop"); }

int RustIdentity::take(std::vector<std::string>& out) {
    out.clear();
    VigilRsBuffer buf{};
    const int st = vigil_rs_identity_take(handle_, &buf);
    std::string b;
    if (buf.ptr) b.assign(reinterpret_cast<const char*>(buf.ptr), buf.len);
    vigil_rs_buffer_free(buf);
    if (st != VIGIL_RS_OK) return check(st, "taking announcements");
    auto u32 = [&](std::size_t at) {
        std::uint32_t v = 0;
        std::memcpy(&v, b.data() + at, 4);
        return v;
    };
    if (b.size() < 4) return check(VIGIL_RS_REFUSED, "taking announcements (short buffer)");
    std::size_t at = 4;
    for (std::uint32_t i = 0, n = u32(0); i < n; ++i) {
        if (at + 4 > b.size()) return check(VIGIL_RS_REFUSED, "taking announcements (short buffer)");
        const std::uint32_t len = u32(at);
        at += 4;
        if (at + len > b.size()) return check(VIGIL_RS_REFUSED, "taking announcements (short buffer)");
        out.emplace_back(b.data() + at, len);
        at += len;
    }
    return VIGIL_RS_OK;
}

int RustIdentity::view(std::string& out) {
    out.clear();
    VigilRsBuffer buf{};
    const int st = vigil_rs_identity_view(handle_, &buf);
    if (buf.ptr) out.assign(reinterpret_cast<const char*>(buf.ptr), buf.len);
    vigil_rs_buffer_free(buf);
    return check(st, "its view");
}

int RustIdentity::digest(std::uint64_t& out) { return check(vigil_rs_identity_digest(handle_, &out), "its digest"); }

int RustIdentity::status() { return check(vigil_rs_identity_status(handle_), "its worker"); }

int RustIdentity::selftestPanic(unsigned place) { return check(vigil_rs_identity_selftest_panic(handle_, place), "a self-test"); }

void RustIdentity::abandon() {
    if (handle_) vigil_rs_identity_free(handle_);
    handle_ = nullptr;
    ctx_ = nullptr;   // deliberately kept alive: a request in flight may still call it
}

void RustIdentity::leak() {
    handle_ = nullptr;
    ctx_ = nullptr;
}

void RustIdentity::destroy() {
    if (handle_) {
        // A poisoned handle refuses the stop, so its worker may still be running: never free the
        // hooks under it.
        if (vigil_rs_identity_stop(handle_) != VIGIL_RS_OK) {
            abandon();
            return;
        }
        vigil_rs_identity_free(handle_);
    }
    handle_ = nullptr;
    delete ctx_;
    ctx_ = nullptr;
}

}  // namespace vigil::shadow
