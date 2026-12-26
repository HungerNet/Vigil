//! Vigil as a library in the game (docs/ARCHITECTURE.md): `Vigil.dll`, which `Vigil.exe` or the Vigil mod loads, and what the mod loads where
//! there is no Windows. Each has its entry and its thread; everything after that is `vigil-runtime`.
//!
//! The crate's `unsafe` code is in the two.
#![allow(unsafe_code)]
#![allow(non_snake_case)]

#[cfg(not(windows))]
mod elsewhere;
#[cfg(windows)]
mod join;
mod wait;
#[cfg(windows)]
mod windows;

/// Java calls it for `vigil.mod.Config`, as it is named: a mod list asks for the screen that is Vigil's configuration.
#[unsafe(no_mangle)]
extern "system" fn Java_vigil_mod_Config_make(env: usize, _class: usize, before: usize) -> usize {
    if wait::is_waiting() { 0 } else { vigil_runtime::sys::entries::screen_for_a_mod_list(env, before) }
}

/// Whether the player has Vigil wait, and it does.
#[unsafe(no_mangle)]
extern "system" fn Java_vigil_mod_Config_waits(_env: usize, _class: usize) -> u8 {
    wait::is_waiting().into()
}

/// The button in the list of mods, while Vigil waits.
#[unsafe(no_mangle)]
extern "system" fn Java_vigil_mod_Config_start(_env: usize, _class: usize) {
    wait::no_longer();
}
