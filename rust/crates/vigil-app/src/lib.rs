//! Vigil's interface in Rust (RUST_PLAN.md P7C, P7C_PLAN.md): the pages, the HUD, the shell,
//! onboarding, search, records and the suspicion language, on the `vigil-ui` toolkit.
//!
//! Ported expression for expression from the C++ `src/ui` (P7C_PLAN.md §2.2): with the same data it draws the
//! pixels the C++ interface drew (tests/fixtures/ui-reference). The data boundary (§2.6):
//!
//! * the **Rust engine** is read directly: [`app::App::render`] borrows it for the frame; the user's
//!   marks edits are collected during the frame ([`state::MarkEdit`]) and applied after it;
//! * the **settings registry** is the runtime's and is reached through the host ([`settings`]);
//! * **identity**, the utilities' activity log and live state, the runtime's status and actions come
//!   from the host ([`host`]);
//! * **saved profiles** live in `vigil_detection::snapshot::SnapshotStore` ([`records`]).
//!
//! No unsafe code: everything platform-specific is `vigil-ui`'s `sys` module.

pub mod app;
pub mod common;
pub mod compatibility;
pub mod host;
pub mod hud;
pub mod marked;
pub mod new_version;
pub mod onboarding;
pub mod pages;
pub mod plain;
pub mod records;
pub mod rows;
pub mod search;
pub mod settings;
pub mod state;
pub mod suspicion;
pub mod wire;

pub use app::App;
