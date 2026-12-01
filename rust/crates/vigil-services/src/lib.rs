//! Vigil's services in Rust (RUST_PLAN.md P6, P6_PLAN.md): the optional Bed Wars utilities and the
//! identity tools, ported expression for expression from `src/utilities` and `src/identity`.
//!
//! | Module | C++ counterpart |
//! |---|---|
//! | [`text`] | `utilities::stripFormatting/lower/trim` and the `"C"`-locale classifications |
//! | [`utilities`] | `utilities.*`: Auto Who, the party detectors, Fast Buy's menu test, the activity log |
//! | [`identity`] | `identity.*`'s pure helpers and the nick-skin pool (`nick_skins.inc`, included) |
//! | [`service`] | `identity::Service`: [`service::State`] (every step it performs under its mutex) and [`service::Service`] (the same steps on a worker thread, with an injectable fetcher and clock) |
//! | [`settings`] | `utilities::registerSettings`, `identity::registerSettings`, as data |
//! | [`digest`] | state digests, twin of `src/shadow/services_digest.cpp` |
//! | [`script`] | the services script: events, results and the runner shared by the shadow in `Vigil.dll`, the offline harness and `vigil-services`; the formatters the threaded service's tap uses |
//! | [`view`] | the view of the identity service: what a host needs after each section to hold an exact copy of its state |
//!
//! In P6 the C++ services drove Vigil and these ran beside them in shadow mode. Since the services
//! switch (RUST_PLAN.md P7A, P7_PLAN.md §3) **these drive**: `Vigil.dll` runs the utilities through
//! the script runner, call by call, and the identity service as the threaded [`service::Service`]
//! (the C++ transport injected as its fetcher); the C++ services stand by and are compared on every
//! event (docs/VALIDATION.md §13).

#![forbid(unsafe_code)]

pub mod digest;
pub mod identity;
pub mod script;
pub mod service;
pub mod settings;
pub mod text;
pub mod utilities;
pub mod view;
