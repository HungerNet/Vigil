//! `vigil_runtime`: Vigil's game runtime in Rust (RUST_PLAN.md P9, P9_PLAN.md §3).
//!
//! The runtime with the engine, the services and the interface (behind `vigil-ffi`), the JNI layer and the tape
//! (`vigil-jni`). `Vigil.dll`'s platform (`vigil-platform`, joined in `vigil-dll`) enters it through [`sys::entries`].
//!
//! The C++ files the module documents name are the originals each module was ported from. They were removed; git
//! history has them up to commit 227451b.

pub use vigil_jni;
pub use vigil_rs;

pub mod clock;
pub mod combat_rules;
pub mod compatibility;
pub mod copy_to_send;
pub mod cost;
pub mod declarations;
pub mod env;
pub mod fixtures;
pub mod game;
pub mod host;
pub mod host_parity;
pub mod java;
pub mod keys;
pub mod log;
pub mod match_recorder;
pub mod names;
pub mod new_version;
pub mod paths;
pub mod registry;
pub mod replay;
pub mod services;
pub mod services_parity;
pub mod start;
pub mod support;
pub mod sys;
pub mod turns;
pub mod ui_driver;
pub mod ui_host;
pub mod utilities;
