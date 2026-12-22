// Which runtime drives (diagnostics.runtime, P9_PLAN.md D12). Since Stage 2 the Rust runtime drives, once
// installed and initialized: the platform's entries (the client pump, the window procedure, the present
// hook, the RenderGlobal natives) hand their calls to its ABI 9 entries (vigil_runtime_abi.h). The C++
// game::Runtime drives when the setting is 1, or when the Rust runtime cannot start.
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
