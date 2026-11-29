//! `vigil_rs` — the C ABI of Vigil's Rust engine (RUST_PLAN.md P4, P5; P4_PLAN.md §3.2,
//! P5_PLAN.md §3.3).
//!
//! Built as a static library (`vigil_rs.lib`) and linked into `Vigil.dll`. Since P5 this engine
//! **drives** Vigil: the C++ host gives it the user's files ([`abi::vigil_rs_engine_set_paths`]),
//! runs every frame through it, and shows the user its state through a C++ view
//! ([`abi::vigil_rs_engine_view`]); the C++ engine runs beside it as the standby. In the C++
//! fallback mode (a hidden setting) the roles of P4 apply: the C++ engine drives and this one runs
//! in **shadow mode**, with no file of its own. In both, the two engines are compared after every
//! frame with the digests of `vigil_detection::digest`.
//!
//! The boundary (`src/shadow/vigil_rs.h` is its C declaration, kept in step by hand and checked at
//! run time with [`abi::vigil_rs_layout_digest`]):
//!
//! * inputs are flat `#[repr(C)]` mirrors of `WorldFrame`/`PlayerFrame`, byte documents
//!   (configuration, marks, history) and UTF-16 paths — data, never pointers into Rust;
//! * outputs are `u64` digests and Rust-owned buffers (a full-state dump, a view update, queued log
//!   messages) that Rust frees;
//! * every entry point runs inside `catch_unwind`: a panic poisons the handle (every later call
//!   returns [`STATUS_POISONED`] without touching it) and never crosses into the game;
//! * the crate is built with `panic = "unwind"`, which the host checks
//!   ([`abi::vigil_rs_panic_unwinds`]) before it creates an engine.
//!
//! Unsafe code exists only in [`abi`].

pub mod abi;
pub mod handle;

/// The C ABI version (`VIGIL_RS_ABI_VERSION` in `vigil_rs.h`). Bumped whenever a function, a struct
/// or a meaning changes (RUST_PLAN.md §11.5). 2: P5's primary role (paths, user marks, history
/// flush, view, log queue; the `VigilRsWStr` struct).
pub const ABI_VERSION: u32 = 2;

/// The library's build information, also the marker CI looks for in the shipped DLL.
pub const BUILD_INFO: &str = concat!("vigil-rs ", env!("CARGO_PKG_VERSION"), " (Vigil Rust engine, C ABI 2)");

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
/// UTF-16 units in a path (the Windows maximum for `\\?\` paths).
pub const MAX_PATH_UNITS: usize = 32_767;
