// The runtime's C ABI (ABI 10, P9_COMPLETION_PLAN.md §3): all the C++ platform calls in vigil_runtime.lib, the
// twin of rust/crates/vigil-runtime/src/sys/{entries,exports}.rs. The tape's part is in vigil_tape.h.
// Paths are UTF-16, log text is bytes. No function throws or unwinds.
#pragma once

#include <cstddef>
#include <cstdint>

#define VIGIL_RS_RUNTIME_ABI 10

extern "C" {

// This interface's version in the library (VIGIL_RS_RUNTIME_ABI), checked before anything else. The components
// behind it (vigil-ffi) keep their own, ABI 8: the runtime checks that one, and the frozen tapes hold it.
uint32_t vigil_rs_runtime_abi(void);

// One line on the channel's log (<data>\logs\<channel>.log). Ignored until vigil_rs_runtime_start named the folder.
void vigil_rs_log_write(const uint8_t* channel, size_t channel_len, const uint8_t* message, size_t len);

// The platform's side of the runtime. Every function is required; `context` is passed back.
struct VigilRsPlatform {
    void* context;
    int32_t (*signal_launcher)(void* context);  // platform::signalLauncher(L"Ready")
    int32_t (*present_hook_slots)(void* context);
    int32_t (*window_hook_active)(void* context);
};

// Everything before the claim: the data folder, the log and its first line, the runtime tape when
// diagnostics.recordTape is on, and the runtime over the platform. dll_path is the DLL's own path. 0, or -1.
int32_t vigil_rs_runtime_start(const uint16_t* dll_path, size_t len, const VigilRsPlatform* platform);
// The bootstrap's JNI (game/bootstrap.rs): attach (retried), the Minecraft class and loader, the pump class. 0, or
// a startup failure: 1 no JVM, 2 no Minecraft class, 3 the class not retained, 4 no getMinecraft. Its log line is
// written and the thread detached; the user's message is the platform's.
int32_t vigil_rs_runtime_attach(void);
// Detaches the bootstrap thread, when the bootstrap ends after a successful attach.
void vigil_rs_runtime_detach(void);
// The runtime over the found window. 0 when initialized, else -1.
int32_t vigil_rs_runtime_initialize(uint64_t hwnd);
// From the bootstrap loop, on the thread vigil_rs_runtime_attach attached.
void vigil_rs_runtime_schedule_pump(void);
// The present hook's frame, inside its tape entry.
void vigil_rs_runtime_swap(uint64_t hdc);
// From the window procedure, inside its tape entry: 1 when handled (the result in *result).
int32_t vigil_rs_runtime_window_message(uint32_t msg, uint64_t wparam, int64_t lparam, int64_t* result);

}  // extern "C"
