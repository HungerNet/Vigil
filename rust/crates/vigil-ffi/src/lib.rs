//! `vigil_rs` — the boundary between Vigil's runtime and its engine, services and interface (RUST_PLAN.md P4-P9).
//!
//! It began as the C ABI of the Rust engine inside a C++ runtime. Both sides are Rust now, and it stays because it
//! holds two things: the panic boundary of each component (a failed component is restarted alone), and the `abi`
//! and `callback` records of the runtime tape, which the frozen tapes of the C++ runtime also hold
//! (P9_COMPLETION_PLAN.md C3). Nothing outside the library can call it: no function has an exported name.
//!
//! The boundary:
//!
//! * inputs are flat `#[repr(C)]` mirrors of `WorldFrame`/`PlayerFrame`, byte documents
//!   (configuration, marks, history) and UTF-16 paths — data, never pointers into Rust;
//! * outputs are `u64` digests and buffers (a full-state dump, queued log messages, query records) that this
//!   crate frees;
//! * every entry point runs inside `catch_unwind`: a panic poisons the handle (every later call
//!   returns [`STATUS_POISONED`] without touching it) and never crosses into the game;
//! * the crate is built with `panic = "unwind"`, which the host checks
//!   ([`abi::vigil_rs_panic_unwinds`]) before it creates an engine.
//!
//! The **services** (`vigil_services`: utilities and identity tools) have their own handles: the utilities call by
//! call ([`abi::vigil_rs_services_new`]), the identity tools as the threaded service behind
//! [`abi::vigil_rs_identity_new`], with the host's transport, settings, log and a tap as callbacks. The
//! **interface** is behind [`abi::vigil_rs_ui_new`].
//!
//! Unsafe code exists only in [`abi`].

pub mod abi;
pub mod handle;

/// The boundary's version. It stays 8: the runtime asks for it at every start, so every tape holds it, the frozen
/// ones too (P9_COMPLETION_PLAN.md C13). Bumped whenever a function, a struct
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
/// other function, every struct and every meaning unchanged. `vigil_rs_engine_bodies` (Minecraft 1.21.11) came later without a new
/// number: only Vigil itself calls the library now, and the number is on every recording.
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
