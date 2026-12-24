//! Vigil's services: the optional Bed Wars utilities and the identity tools.
//!
//! | Module | What |
//! |---|---|
//! | [`text`] | Formatting codes, lower case, trimming, and which bytes are letters, digits and spaces |
//! | [`utilities`] | Auto Who, the party detectors, Fast Buy's menu test, the activity log |
//! | [`identity`] | The identity tools' pure helpers and the nick-skin pool (`nick_skins.inc`, included) |
//! | [`service`] | The identity service: [`service::State`] (every step it performs under its lock) and [`service::Service`] (the same steps on a worker thread, with an injectable fetcher and clock) |
//! | [`settings`] | The settings both declare, as data |
//! | [`digest`] | State digests |
//! | [`script`] | The services script: events, results and the runner the runtime, the offline harness and `vigil-services` share; the formatters the threaded service's tap uses |
//! | [`view`] | The view of the identity service: what a host needs after each section to hold an exact copy of its state |
//!
//! `Vigil.dll` runs the utilities through the script runner, call by call, and the identity service as the threaded
//! [`service::Service`] with the runtime's transport as its fetcher. What they give is compared with a frozen reference that C++
//! services wrote (tests/fixtures/services-reference; docs/VALIDATION.md §13); that code is in git's history (commit 227451b).

#![forbid(unsafe_code)]

pub mod digest;
pub mod identity;
pub mod script;
pub mod service;
pub mod settings;
pub mod text;
pub mod utilities;
pub mod view;
