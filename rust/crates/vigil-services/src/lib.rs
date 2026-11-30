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
//! | [`script`] | the services script: events, results and the runner shared by the shadow in `Vigil.dll`, the offline harness and `vigil-services` |
//!
//! The C++ services drive Vigil in P6; these run beside them in shadow mode and are proven equal
//! offline (docs/VALIDATION.md §13). They make no network request in P6: the shadow replays the
//! C++ service's requests and responses and checks that this state machine asks for the same URLs.

#![forbid(unsafe_code)]

pub mod digest;
pub mod identity;
pub mod script;
pub mod service;
pub mod settings;
pub mod text;
pub mod utilities;
