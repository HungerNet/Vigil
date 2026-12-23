// The platform's records on the runtime tape (RUST_PLAN.md P9, P9_PLAN.md §4.2): the C declarations of
// rust/crates/vigil-jni/src/sys/exports.rs. While a recording runs (vigil_rs_tape_active), each piece of the
// bootstrap's work and each entry from the game or Windows is one BEGIN and END record. With no recording
// running a tap is one relaxed atomic load.
#pragma once

#include <cstddef>
#include <cstdint>
#include <initializer_list>

extern "C" {

// One value of a tap. kind: a tape value type (tape.rs `Value`); ptr and len are for kinds with bytes.
struct VigilRsTapeValue {
    uint8_t kind;
    uint64_t bits;
    const uint8_t* ptr;
    size_t len;
};

int32_t vigil_rs_tape_active(void);
void vigil_rs_tape_set_thread(uint8_t thread);
void vigil_rs_tape_begin(uint8_t tag, uint16_t op, const VigilRsTapeValue* values, size_t n);
void vigil_rs_tape_end(uint8_t tag, const VigilRsTapeValue* values, size_t n);

}  // extern "C"

namespace vigil::tape {

// The channels, threads and operation codes the platform uses (tape.rs `tag` and `thread`, taps.rs).
enum : uint8_t { kEntry = 5, kPlatform = 8 };
enum : uint8_t { kBootstrap = 0, kClient = 1 };
namespace entry {
enum : uint16_t { kBootstrap = 1, kWindowMessage = 5, kSwapBuffers = 6 };
}
namespace platform {
// The bootstrap's own work, its log lines nested (strict replay answers the call and skips them).
enum : uint16_t { kClaimRuntime = 5, kFindGameWindow = 6, kInstallHooks = 7, kEnsureHooks = 8 };
}

inline VigilRsTapeValue Bool(bool v) { return {1, v ? 1u : 0u, nullptr, 0}; }
inline VigilRsTapeValue I64(int64_t v) { return {6, static_cast<uint64_t>(v), nullptr, 0}; }
inline VigilRsTapeValue U64(uint64_t v) { return {13, v, nullptr, 0}; }

// One tapped call: BEGIN when made (if a recording runs), END with end() or, with no values, when it goes
// out of scope.
class Call {
public:
    Call(uint8_t tag, uint16_t op, std::initializer_list<VigilRsTapeValue> values = {})
        : tag_(tag), on_(vigil_rs_tape_active() != 0) {
        if (on_) vigil_rs_tape_begin(tag, op, values.begin(), values.size());
    }
    Call(const Call&) = delete;
    Call& operator=(const Call&) = delete;
    ~Call() { end({}); }
    void end(std::initializer_list<VigilRsTapeValue> values) {
        if (!on_) return;
        on_ = false;
        vigil_rs_tape_end(tag_, values.begin(), values.size());
    }

private:
    uint8_t tag_;
    bool on_;
};

// An entry from the game or Windows on `thread`: tags the thread, then records the entry.
class Entry : public Call {
public:
    Entry(uint8_t thread, uint16_t op, std::initializer_list<VigilRsTapeValue> values = {})
        : Call((vigil_rs_tape_set_thread(thread), kEntry), op, values) {}
};

}  // namespace vigil::tape
