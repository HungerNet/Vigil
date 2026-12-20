// The runtime's own C ABI (ABI 9, RUST_PLAN.md P9, P9_PLAN.md §3): the twin of
// rust/crates/vigil-runtime/src/sys/exports.rs. The JNI proxy and the tape are declared in vigil_tape.h.
//
//   vigil_rs_log_*            the one log writer (P9_PLAN.md D10); core/log forwards to it in Vigil.dll
//                             (rust_log.h). Paths are UTF-16, log text is bytes.
//   vigil_rs_data_directory   the data folder, with the VIGIL_DATA_DIR override (G8)
//
// Buffers are released with vigil_rs_buffer_free (vigil_rs.h).
#pragma once

#include "vigil_rs.h"

#include <cstddef>
#include <cstdint>

extern "C" {

void vigil_rs_log_init(const uint16_t* dir, size_t len);
void vigil_rs_log_write(const uint8_t* channel, size_t channel_len, const uint8_t* message, size_t len);
// Each line as a little-endian u32 length and its bytes, newest last. 0, or -1 (a null buffer).
int32_t vigil_rs_log_recent(size_t max, VigilRsBuffer* out);
// UTF-16LE bytes, no terminator. 0, or -1 (a null buffer).
int32_t vigil_rs_data_directory(const uint16_t* fallback, size_t len, VigilRsBuffer* out);

}  // extern "C"
