// The JNI proxy and the runtime tape (RUST_PLAN.md P9, P9_PLAN.md §4.1, §4.2): part of C ABI 9 of
// vigil_runtime.lib, declared here (the twin of rust/crates/vigil-jni/src/sys/exports.rs and taps.rs).
//
// The C++ runtime's taps record each boundary call of §4.2 with vigil_rs_tape_begin/_end while a
// recording runs (vigil_rs_tape_active), and its JNI entries wrap their JNIEnv* with vigil_rs_jni_wrap,
// so every JNI call is recorded by the one proxy both runtimes use. With no recording running, wrap
// returns the environment itself and a tap is one relaxed atomic load: behaviour is unchanged.
#pragma once

#include <cstddef>
#include <cstdint>
#include <cstring>
#include <initializer_list>
#include <string>

extern "C" {

// One value of a tap. kind: a tape value type (VIGIL_TAPE_*), or VIGIL_TAPE_RAW_OBJECT for a live jobject
// (bits) that the recorder turns into its tape identity.
struct VigilRsTapeValue {
    uint8_t kind;
    uint64_t bits;
    const uint8_t* ptr;
    size_t len;
};

struct VigilRsTapeBuffer {
    uint8_t* ptr;
    size_t len;
};

uintptr_t vigil_rs_jni_wrap(uintptr_t env);
uintptr_t vigil_rs_jni_wrap_always(uintptr_t env);
uintptr_t vigil_rs_jni_unwrap(uintptr_t env);
int32_t vigil_rs_jni_slot_count(void);
int32_t vigil_rs_jni_slot_index(const char* name);

int32_t vigil_rs_tape_start(const uint16_t* path, size_t len, const uint8_t* header, size_t header_len, uint64_t max_bytes,
                            uint64_t max_ms);
void vigil_rs_tape_stop(void);
int32_t vigil_rs_tape_active(void);
void vigil_rs_tape_set_thread(uint8_t thread);
void vigil_rs_tape_begin(uint8_t tag, uint16_t op, const VigilRsTapeValue* values, size_t n);
void vigil_rs_tape_end(uint8_t tag, const VigilRsTapeValue* values, size_t n);
int32_t vigil_rs_tape_dump(const uint8_t* bytes, size_t len, VigilRsTapeBuffer* out);
void vigil_rs_tape_buffer_free(VigilRsTapeBuffer buf);

}  // extern "C"

namespace vigil::tape {

// Value types (tape.rs `Value`).
enum : uint8_t {
    kVoid = 0, kBool = 1, kByte = 2, kChar = 3, kShort = 4, kInt = 5, kLong = 6, kFloat = 7, kDouble = 8,
    kObj = 9, kMid = 10, kFid = 11, kBytes = 12, kU64 = 13, kRawObject = 100,
};

// Channels (tape.rs `tag`).
enum : uint8_t {
    kJni = 1, kVm = 2, kAbi = 3, kCallback = 4, kEntry = 5, kClock = 6, kWin = 7, kPlatform = 8, kFile = 9,
    kLog = 10, kMark = 11,
};

// Threads (tape.rs `thread`).
enum : uint8_t { kBootstrap = 0, kClient = 1, kOther = 2 };

// Operation codes (rust/crates/vigil-jni/src/ops.rs `vm`, taps.rs).
namespace vm {
enum : uint16_t { kGetCreatedJavaVMs = 1, kAttachCurrentThread = 2, kGetEnv = 3, kDetachCurrentThread = 4 };
}
namespace entry {
enum : uint16_t {
    kBootstrap = 1, kClientPump = 2, kAfterRenderEntities = 3, kInstallRenderGlobal = 4, kWindowMessage = 5,
    kSwapBuffers = 6,
};
}
namespace clock {
enum : uint16_t { kTickCount = 1, kPerfCounter = 2, kPerfFrequency = 3, kTime = 4, kLocalTime = 5, kEpochMs = 6, kSteady = 7 };
}
namespace win {
enum : uint16_t {
    kWindowFromDC = 1, kClientRect = 2, kMapVirtualKey = 3, kKeyState = 4, kKeyName = 5, kSetCursor = 6, kShellOpen = 7,
};
}
namespace file {
enum : uint16_t { kReplace = 1, kAppend = 2 };
}
namespace platform {
enum : uint16_t {
    kPumpInflight = 1, kSignalLauncher = 2, kPresentHookSlots = 3, kWindowHookActive = 4,
    // The bootstrap's own work, its log lines nested (strict replay answers the call and skips them).
    kClaimRuntime = 5, kFindGameWindow = 6, kInstallHooks = 7, kEnsureHooks = 8,
    // The identity tools' HTTPS transport: the URL (MaskUrl) -> ok, status, body, error.
    kHttpGet = 9,
};
}

inline bool Active() { return vigil_rs_tape_active() != 0; }

inline VigilRsTapeValue I64(int64_t v) { return {kLong, static_cast<uint64_t>(v), nullptr, 0}; }
inline VigilRsTapeValue I32(int32_t v) { return {kInt, static_cast<uint64_t>(static_cast<uint32_t>(v)), nullptr, 0}; }
inline VigilRsTapeValue U64(uint64_t v) { return {kU64, v, nullptr, 0}; }
inline VigilRsTapeValue Bool(bool v) { return {kBool, v ? 1u : 0u, nullptr, 0}; }
inline VigilRsTapeValue Bytes(const void* p, size_t n) { return {kBytes, 0, static_cast<const uint8_t*>(p), n}; }
inline VigilRsTapeValue Raw(const void* obj) { return {kRawObject, reinterpret_cast<uintptr_t>(obj), nullptr, 0}; }
// A request URL as the tape keeps it: the Bordic key (`key=` up to the next `&`) masked, as the services script
// does (taps.rs mask_url).
inline std::string MaskUrl(const std::string& url) {
    std::string out;
    out.reserve(url.size());
    for (size_t i = 0; i < url.size();) {
        if (url.compare(i, 4, "key=") == 0) {
            out += "key=<masked>";
            i += 4;
            while (i < url.size() && url[i] != '&') ++i;
            continue;
        }
        out += url[i++];
    }
    return out;
}

inline VigilRsTapeValue F64(double v) {
    uint64_t b = 0;
    static_assert(sizeof b == sizeof v);
    std::memcpy(&b, &v, sizeof b);
    return {kDouble, b, nullptr, 0};
}

// One tapped call: BEGIN when made (if a recording runs), END with end() or, with no values, when it goes
// out of scope. With no recording running it costs one call to vigil_rs_tape_active.
class Call {
public:
    Call(uint8_t tag, uint16_t op, std::initializer_list<VigilRsTapeValue> values = {}) : tag_(tag), on_(Active()) {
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
