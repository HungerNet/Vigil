//! `vigil_rs` — the C ABI of Vigil's Rust engine (RUST_PLAN.md P4, P4_PLAN.md §3.2).
//!
//! Built as a static library (`vigil_rs.lib`) and linked into `Vigil.dll`, where the C++ host runs
//! this engine in **shadow mode**: the C++ engine drives the product, this one receives the same
//! frames, configuration, marks and history, and the two are compared after every frame with the
//! digests of `vigil_detection::digest`. Nothing this engine concludes reaches the user, and it
//! writes no file.
//!
//! The boundary (`src/shadow/vigil_rs.h` is its C declaration, kept in step by hand and checked at
//! run time with [`abi::vigil_rs_layout_digest`]):
//!
//! * inputs are flat `#[repr(C)]` mirrors of `WorldFrame`/`PlayerFrame` and byte documents
//!   (configuration, marks, history) — data, never pointers into Rust;
//! * outputs are `u64` digests and, for a difference report, a Rust-owned buffer that Rust frees;
//! * every entry point runs inside `catch_unwind`: a panic poisons the handle (every later call
//!   returns [`STATUS_POISONED`] without touching it) and never crosses into the game;
//! * the crate is built with `panic = "unwind"`, which the host checks
//!   ([`abi::vigil_rs_panic_unwinds`]) before it creates an engine.
//!
//! Unsafe code exists only in [`abi`].

pub mod abi;
pub mod shadow;

/// The C ABI version (`VIGIL_RS_ABI_VERSION` in `vigil_rs.h`). Bumped whenever a function, a struct
/// or a meaning changes (RUST_PLAN.md §11.5).
pub const ABI_VERSION: u32 = 1;

/// The library's build information, also the marker CI looks for in the shipped DLL.
pub const BUILD_INFO: &str = concat!("vigil-rs ", env!("CARGO_PKG_VERSION"), " (Vigil Rust engine, C ABI 1)");

pub const STATUS_OK: i32 = 0;
/// A null pointer, a bad document or a bad frame: refused, the engine is unchanged.
pub const STATUS_REFUSED: i32 = 1;
/// A panic was caught inside the call; the engine is poisoned from now on.
pub const STATUS_PANICKED: i32 = 2;
/// An earlier call panicked; this call did nothing.
pub const STATUS_POISONED: i32 = 3;

/// Bounds on every length that crosses the boundary (anything above is refused).
pub const MAX_PLAYERS: usize = 4096;
pub const MAX_CHAT_LINES: usize = 4096;
pub const MAX_STRING: usize = 1 << 20;
pub const MAX_DOCUMENT: usize = 64 << 20;
