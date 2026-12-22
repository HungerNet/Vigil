// What the JNI tests call in vigil_jni.lib (rust/crates/vigil-jni/src/sys/test_exports.rs, built with the cargo
// feature `cpp-tests`; Vigil.dll's library does not have it).
#pragma once

#include <cstddef>
#include <cstdint>

extern "C" {

struct VigilRsTapeBuffer {
    uint8_t* ptr;
    size_t len;
};

// The recording proxy for `env` while a recording runs, else `env` itself; and the environment behind a proxy.
uintptr_t vigil_rs_jni_wrap(uintptr_t env);
uintptr_t vigil_rs_jni_unwrap(uintptr_t env);
// The function table's slots: how many, and a function's by name (-1: none).
int32_t vigil_rs_jni_slot_count(void);
int32_t vigil_rs_jni_slot_index(const char* name);
// A recording to `path` (UTF-16) with a JSON header (0: started), its end, and a tape's text.
int32_t vigil_rs_tape_start(const uint16_t* path, size_t len, const uint8_t* header, size_t header_len, uint64_t max_bytes,
                            uint64_t max_ms);
void vigil_rs_tape_stop(void);
int32_t vigil_rs_tape_dump(const uint8_t* bytes, size_t len, VigilRsTapeBuffer* out);
void vigil_rs_tape_buffer_free(VigilRsTapeBuffer buf);

}  // extern "C"
