//! `vigil_runtime`: Vigil's game runtime in Rust (RUST_PLAN.md P9, P9_PLAN.md §3).
//!
//! Built as the static library every C++ binary links (`vigil_runtime.lib`). It carries the component
//! C ABI of `vigil-ffi` (engine, services, identity, interface: ABI 1-8, unchanged), the JNI proxy and
//! the tape (`vigil-jni`), and the runtime's own entries (ABI 9).

// The component ABI and the JNI/tape ABI are linked through these crates' exports.
pub use vigil_jni;
pub use vigil_rs;

pub mod clock;
pub mod declarations;
pub mod env;
pub mod fixtures;
pub mod game;
pub mod host;
pub mod host_parity;
pub mod jshadow;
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
