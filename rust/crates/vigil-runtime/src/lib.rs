//! `vigil_runtime`: Vigil's game runtime.
//!
//! The runtime with the engine, the services and the interface (behind the guard of `parts`), the JNI layer and the tape
//! (`vigil-jni`). `Vigil.dll`'s platform (`vigil-platform`, joined in `vigil-dll`) enters it through [`sys::entries`].
//!
//! It was ported from C++, which is in git's history up to commit 227451b.

pub use vigil_jni;

pub mod clock;
pub mod combat_rules;
pub mod compatibility;
pub mod copy_to_send;
pub mod cost;
pub mod declarations;
pub mod discord;
pub mod env;
pub mod film;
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
pub mod old_names;
pub mod parts;
pub mod paths;
pub mod registry;
pub mod replay;
pub mod replay_convert;
pub mod replay_files;
pub mod secrets;
pub mod services;
pub mod services_parity;
pub mod start;
pub mod support;
pub mod sys;
pub mod turns;
pub mod ui_driver;
pub mod ui_host;
pub mod utilities;
