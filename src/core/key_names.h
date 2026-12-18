#pragma once
// Vigil — a virtual key's name as Vigil prints it ("Right Shift", "F6", "J"): the runtime's chat
// notices (activation, utility hotkeys) and the launcher's "press … in game" line.
//
// The C++ interface's widgets.cpp keyName, moved here unchanged when that interface was removed
// (RUST_PLAN.md P7C-1, P7C_COMPLETION_PLAN.md §10): the launcher and the runtime both use it. The
// Rust interface names keys with its own twin (vigil-ui widgets.rs key_name).

#include <string>

namespace vigil {

std::string keyName(int vk);

}  // namespace vigil
