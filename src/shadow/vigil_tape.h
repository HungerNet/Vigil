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

inline bool Active() { return vigil_rs_tape_active() != 0; }

inline VigilRsTapeValue I64(int64_t v) { return {kLong, static_cast<uint64_t>(v), nullptr, 0}; }
inline VigilRsTapeValue I32(int32_t v) { return {kInt, static_cast<uint64_t>(static_cast<uint32_t>(v)), nullptr, 0}; }
inline VigilRsTapeValue U64(uint64_t v) { return {kU64, v, nullptr, 0}; }
inline VigilRsTapeValue Bool(bool v) { return {kBool, v ? 1u : 0u, nullptr, 0}; }
inline VigilRsTapeValue Bytes(const void* p, size_t n) { return {kBytes, 0, static_cast<const uint8_t*>(p), n}; }
inline VigilRsTapeValue Raw(const void* obj) { return {kRawObject, reinterpret_cast<uintptr_t>(obj), nullptr, 0}; }
inline VigilRsTapeValue F64(double v) {
    uint64_t b = 0;
    static_assert(sizeof b == sizeof v);
    std::memcpy(&b, &v, sizeof b);
    return {kDouble, b, nullptr, 0};
}

}  // namespace vigil::tape
