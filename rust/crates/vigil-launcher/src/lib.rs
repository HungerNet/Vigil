//! Vigil.exe in Rust (RUST_PLAN.md P8, P8_PLAN.md §3): the launcher that writes the embedded runtime to
//! `%LOCALAPPDATA%\Vigil\runtime`, finds Lunar Client, loads Vigil.dll into it and waits for the
//! runtime's handshake, with its window drawn by `vigil-ui`. A port of the C++ launcher
//! (src/platform/launcher*.cpp and runtime_guard.cpp's launcher half, removed at the P8 completion; last
//! built in 1.0-dev.31) that keeps every behaviour, message and frame; the launcher instruments
//! (tools/ci/launcher_parity.py) prove it against the references frozen from the C++ launcher
//! (tests/fixtures/launcher-reference).
//!
//!   ask        what the window asks before installing, replacing and removing
//!   background the Vigil that waits beside the clock and connects by itself
//!   flow       the worker: the four steps, extraction, detection, injection, the handshake
//!   guard      which runtime a game already has (the handshake itself: `vigil-handshake`)
//!   selfcheck  `--self-check` and `--version`
//!   view       one frame of the window
//!   watch      which game to connect to, for the Vigil that waits beside the clock
//!   taskbar    the pinned-taskbar label
//!   install    installing, replacing and removing Vigil (docs/plans/INSTALLING.md)
//!   update     looking for a new version that is signed, and fetching it
//!   logfile    `launcher.log` (core/log.cpp's file format and rotation)
//!   paths      the data folder, the 2.0 migration, `lexically_normal`
//!   sha256     the digest runtime files are compared by
//!   sys        the platform bindings (the crate's only unsafe code)

pub mod ask;
pub mod background;
pub mod flow;
pub mod guard;
pub mod install;
pub mod logfile;
pub mod paths;
pub mod selfcheck;
pub mod sha256;
pub mod sys;
pub mod taskbar;
pub mod update;
pub mod view;
pub mod watch;

/// The product version and build this executable was built as (CMake passes them to build.rs).
pub const VERSION: &str = env!("VIGIL_VERSION");
pub const BUILD_ID: &str = env!("VIGIL_BUILD_ID");

/// The four faces (Regular, Medium, SemiBold, Display SemiBold) from a module's RCDATA 201–204, in the
/// order `vigil_ui::font::set_font_data` takes them; a missing face is an empty slice (not registered).
/// `Vigil.exe` reads its own; the harness reads `Vigil.exe`'s (`--fonts-exe`), so the instruments draw
/// with the fonts the product carries.
pub fn fonts_of(module: sys::Handle) -> [&'static [u8]; 4] {
    [res::FONT_REGULAR, res::FONT_MEDIUM, res::FONT_SEMIBOLD, res::FONT_DISPLAY]
        .map(|id| sys::rcdata_in(module, id).unwrap_or(&[]))
}

/// Resource ids (assets/resources.h).
pub mod res {
    pub const FONT_REGULAR: u16 = 201;
    pub const FONT_MEDIUM: u16 = 202;
    pub const FONT_SEMIBOLD: u16 = 203;
    pub const FONT_DISPLAY: u16 = 204;
    pub const APP_ICON: u16 = 1;
    pub const EMBEDDED_DLL: u16 = 301;
}
