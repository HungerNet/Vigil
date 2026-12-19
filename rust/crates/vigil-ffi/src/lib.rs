//! `vigil_rs` — the C ABI of Vigil's Rust engine (RUST_PLAN.md P4, P5; P4_PLAN.md §3.2,
//! P5_PLAN.md §3.3).
//!
//! Built as a static library (`vigil_rs.lib`) and linked into `Vigil.dll`. Since P5 this engine
//! **drives** Vigil: the C++ host gives it the user's files ([`abi::vigil_rs_engine_set_paths`]) and
//! runs every frame through it. Since the completion of P5 it is Vigil's only engine. Since the P7D
//! completion (ABI 8) nothing of the C++ engine model remains on either side: the runtime reads the
//! engine through the queries ([`abi::vigil_rs_engine_query`]), the interface reads it directly, and the
//! C++ view, its feed and the P4 shadow role's entry points were removed.
//!
//! The boundary (`src/shadow/vigil_rs.h` is its C declaration, kept in step by hand and checked at
//! run time with [`abi::vigil_rs_layout_digest`]):
//!
//! * inputs are flat `#[repr(C)]` mirrors of `WorldFrame`/`PlayerFrame`, byte documents
//!   (configuration, marks, history) and UTF-16 paths — data, never pointers into Rust;
//! * outputs are `u64` digests and Rust-owned buffers (a full-state dump, queued log messages, query
//!   records) that Rust frees;
//! * every entry point runs inside `catch_unwind`: a panic poisons the handle (every later call
//!   returns [`STATUS_POISONED`] without touching it) and never crosses into the game;
//! * the crate is built with `panic = "unwind"`, which the host checks
//!   ([`abi::vigil_rs_panic_unwinds`]) before it creates an engine.
//!
//! Since P6 the library also carries the **services** (`vigil_services`: utilities and identity
//! tools), behind their own handle ([`abi::vigil_rs_services_new`]). Since P7A (the services switch)
//! they **drive**: the utilities through that handle, call by call, and the identity tools as the
//! threaded service behind [`abi::vigil_rs_identity_new`], with the host's transport, settings,
//! log and a tap as callbacks; the C++ services stand by (P7_PLAN.md §3).
//!
//! Unsafe code exists only in [`abi`].

pub mod abi;
pub mod handle;

/// The C ABI version (`VIGIL_RS_ABI_VERSION` in `vigil_rs.h`). Bumped whenever a function, a struct
/// or a meaning changes (RUST_PLAN.md §11.5). 2: P5's primary role (paths, user marks, history
/// flush, view, log queue; the `VigilRsWStr` struct). 3: P6's services (`vigil_rs_services_*`: the
/// utilities and identity tools run beside the C++ services in shadow mode); every ABI 2 function,
/// struct and meaning unchanged. 4: P7A's services switch (`vigil_rs_identity_*`: the threaded Rust
/// identity service with the host's callbacks, `VigilRsIdentityHost`); every ABI 3 function, struct
/// and meaning unchanged. 5: P7C's interface (`vigil_rs_ui_*`: the Rust UI with the host's callbacks,
/// `VigilRsUiHost`, `VigilRsUiState`, `vigil_rs_out_put`); every ABI 4 function, struct and meaning
/// unchanged. 6: P7C-1, the C++ interface removed (`vigil_rs_theme_highlight`: the world highlight's
/// colors from the Rust theme; interface commands 16 and 17); every ABI 5 function, struct and meaning
/// unchanged. 7: P7D, the runtime reads the Rust engine (`vigil_rs_engine_query`,
/// `vigil_rs_schema_document`, `vigil_rs_schema_warns`, the `extras` digest kind); every ABI 6
/// function, struct and meaning unchanged. 8: the P7D completion, the C++ view and engine model removed
/// (`vigil_rs_engine_view`, `_set_user_marks`, `_set_marks` and `_load_history` removed;
/// `vigil_rs_engine_edit_marks` and `vigil_rs_engine_parity` added for the offline host harness); every
/// other function, every struct and every meaning unchanged.
pub const ABI_VERSION: u32 = 8;

/// The library's build information, also the marker CI looks for in the shipped DLL.
pub const BUILD_INFO: &str = concat!("vigil-rs ", env!("CARGO_PKG_VERSION"), " (Vigil Rust engine, C ABI 8)");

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
