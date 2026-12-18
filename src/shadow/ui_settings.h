#pragma once
// Vigil — the interface's settings (RUST_PLAN.md P7C-1, P7C_COMPLETION_PLAN.md §3.2).
//
// The Rust interface reads and writes the settings registry through its bridge (rust_ui.h); the
// registry declares them. Until P7C-1 the C++ interface declared them (App::initialize, sound.cpp);
// the declarations moved here unchanged, and their every field is checked against the frozen
// reference tests/fixtures/ui-reference/settings-declarations.txt (V4).

namespace vigil::shadow {

// Registers the interface's settings (appearance, accessibility, sounds, alerts, keybinds, the
// introduction, the theme editor), then the utilities' and identity tools'. Call once, after the
// engine's and the runtime's settings and before Settings::load().
void registerInterfaceSettings();

}  // namespace vigil::shadow
