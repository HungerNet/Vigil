// Which runtime drives (diagnostics.runtime, P9_PLAN.md D12). In Stage 1 the C++ runtime drives unless the
// setting is 2 and the Rust runtime installed and initialized; then the platform's entries (the client
// pump, the window procedure, the present hook, the RenderGlobal natives) hand their calls to the Rust
// runtime's ABI 9 entries (vigil_runtime_abi.h) instead of game::Runtime.
#pragma once

#include <atomic>

namespace vigil::platform {

inline std::atomic<bool>& rustDrivesFlag() {
    static std::atomic<bool> flag{false};
    return flag;
}

inline bool rustDrives() { return rustDrivesFlag().load(std::memory_order_acquire); }
inline void setRustDrives(bool on) { rustDrivesFlag().store(on, std::memory_order_release); }

}  // namespace vigil::platform
