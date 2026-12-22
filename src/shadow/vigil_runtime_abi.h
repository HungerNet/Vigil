// The runtime's own C ABI (ABI 9, RUST_PLAN.md P9, P9_PLAN.md §3): the twin of
// rust/crates/vigil-runtime/src/sys/exports.rs. The JNI proxy and the tape are declared in vigil_tape.h.
//
//   vigil_rs_log_*            the one log writer (P9_PLAN.md D10); core/log forwards to it in Vigil.dll
//                             (rust_log.h). Paths are UTF-16, log text is bytes.
//   vigil_rs_data_directory   the data folder, with the VIGIL_DATA_DIR override (G8)
//   vigil_rs_runtime_*        the Rust runtime's entries (sys/entries.rs): the platform starts it with its
//                             callbacks, then hands it the runtime calls unless diagnostics.runtime is 1
//   vigil_rs_jshadow_*        the live JNI shadow (sys/jshadow.rs, P9_PLAN.md §4.3): the C++ runtime hands
//                             each read point's readout to the Rust adapter, which reads beside it (jni_shadow.h)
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

// The platform's side of the Rust runtime. Every member is required; `context` is passed back.
struct VigilRsPlatform {
    void* context;
    int32_t (*signal_launcher)(void* context);      // platform::signalLauncher(L"Ready") (not the tap)
    int32_t (*present_hook_slots)(void* context);
    int32_t (*window_hook_active)(void* context);
    int32_t (*jvm_attached)(void* context);
    void* (*current_env)(void* context);            // game::currentEnv(): the recording JNIEnv*, or null
    const void* after_render_native;                // the RenderGlobal hook's natives, which forward to
    const void* install_native;                     // the two entries below when Rust drives
};

// Everything before the claim: the data folder, the switches, the log and its first line, the runtime tape and the
// installation. dll_path is the DLL's own path. 0: the Rust runtime drives. 1: diagnostics.runtime is 1, nothing
// was done. -1: it could not start; the log and the tape may run already (the C++ runtime takes over and says so).
int32_t vigil_rs_runtime_start(const uint16_t* dll_path, size_t len, const VigilRsPlatform* platform);
// The installation alone. 0, or -1 (an incomplete platform).
int32_t vigil_rs_runtime_install(const VigilRsPlatform* platform);
void vigil_rs_runtime_set_globals(void* mc_class, void* get_minecraft, void* class_loader);
// The bootstrap's JNI (game/bootstrap.rs): attach (retried), the Minecraft class and loader, the pump class and
// its native. 0 with the JavaVM* in *vm, or a startup failure: 1 no JVM, 2 no Minecraft class, 3 the class not
// retained, 4 no getMinecraft (the log line is written; the user's message is the platform's).
int32_t vigil_rs_runtime_attach(void** vm);
// schedulePump, from the bootstrap loop on the thread vigil_rs_runtime_attach attached.
void vigil_rs_runtime_schedule_pump(void);
// The bootstrap's globals (as vigil_rs_runtime_set_globals takes them); each out pointer may be null.
void vigil_rs_runtime_globals(void** mc_class, void** get_minecraft, void** class_loader);
// 0 when initialized, -1 otherwise.
int32_t vigil_rs_runtime_initialize(const uint16_t* dll_dir, size_t len, uint64_t hwnd);
void vigil_rs_runtime_pump(void* env, void* mc, uint32_t scheduled);
void vigil_rs_runtime_render_entities(void* env);
void vigil_rs_runtime_install_render_global(void* env);
// The present hook's frame, inside its tape entry: the pump with this thread's environment, then swap_buffers.
void vigil_rs_runtime_swap(uint64_t hdc);
void vigil_rs_runtime_swap_buffers(uint64_t hdc);
// 1 when handled (the result in *result).
int32_t vigil_rs_runtime_window_message(uint32_t msg, uint64_t wparam, int64_t lparam, int64_t* result);
void vigil_rs_runtime_shutdown(void* env);

struct VigilRsTapeValue;  // vigil_tape.h
// 0 when started (once per process); dir is the data folder.
int32_t vigil_rs_jshadow_start(const uint16_t* dir, size_t len);
int32_t vigil_rs_jshadow_active(void);
// One step (1..7, jni_shadow.h) after the C++ read: 1 if the readouts are equal, 0 when the shadow stopped.
// aux: S4's VigilRsFrame when sampled, S5's menu screen (a global reference), else null.
int32_t vigil_rs_jshadow_step(void* env, void* mc, uint32_t step, double now, uint64_t cpp_ns,
                              const VigilRsTapeValue* values, size_t n, const void* aux);
// The Diagnostics row (host query 19): empty when no shadow started.
int32_t vigil_rs_jshadow_report(VigilRsBuffer* out);

}  // extern "C"
