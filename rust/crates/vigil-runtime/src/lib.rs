//! `vigil_runtime`: Vigil's game runtime in Rust (RUST_PLAN.md P9, P9_PLAN.md §3).
//!
//! Built as the static library `Vigil.dll` links (`vigil_runtime.lib`): the runtime with the engine, the services and
//! the interface (behind `vigil-ffi`), the JNI layer and the tape (`vigil-jni`). The C++ platform (`src/platform`)
//! enters it through the functions of [`sys::entries`] (ABI 10).
//!
//! The C++ files the module documents name are the originals each module was ported from. They were removed; git
//! history has them up to commit 227451b.

pub use vigil_jni;
pub use vigil_rs;

pub mod clock;
pub mod declarations;
pub mod env;
pub mod fixtures;
pub mod game;
pub mod host;
pub mod host_parity;
pub mod log;
pub mod paths;
pub mod registry;
pub mod replay;
pub mod services;
pub mod services_parity;
pub mod start;
pub mod support;
pub mod sys;
pub mod ui_driver;
pub mod ui_host;
pub mod utilities;
