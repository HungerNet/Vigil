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
#[cfg(windows)]
mod windows;

/// Java calls it for `vigil.mod.Config`, as it is named: a mod list asks for the screen that is Vigil's configuration.
#[unsafe(no_mangle)]
extern "system" fn Java_vigil_mod_Config_make(env: usize, _class: usize, before: usize) -> usize {
    vigil_runtime::sys::entries::screen_for_a_mod_list(env, before)
}
