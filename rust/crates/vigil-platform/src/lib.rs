//! `Vigil.dll`'s own work in the game's process (RUST_PLAN.md P10, P10_PLAN.md; in C++ until 1.0-dev.35): the
//! bootstrap thread, the claim on the game, the search for its window, and the two hooks. It installs hooks and
//! decides nothing about the game. What happens in them is the runtime's, behind the trait [`Runtime`].
//!
//! | Module | What |
//! |---|---|
//! | `bootstrap` | The thread `DllMain` starts: everything from the claim to the loop that keeps the hooks |
//! | `window` | Which window is the game's |
//! | `input` | The window procedures in front of the game's, and when Vigil hooks a window |
//! | `imports` | Where a module holds the address of `SwapBuffers` |
//! | `present` | The `SwapBuffers` hook over the loaded modules |
//! | `sys` | Every Win32 call, the only module with `unsafe` code |
//!
//! `window`, `imports` and the decisions of `input` are plain functions over plain values.
//!
//! Two rules hold whatever fails in Vigil: a swap always reaches the driver, and a window message always reaches the
//! game (unless the runtime took it, as an open menu does). No panic leaves a hook.

pub mod bootstrap;
pub mod imports;
pub mod input;
pub mod present;
pub mod sys;
pub mod window;

/// The runtime, as the platform calls it (`vigil-dll` joins the two). Every function may be called from any thread;
/// none may panic.
pub trait Runtime: Sync {
    /// Everything before the claim: the data folder, the log, the tape. `dll` is the DLL's own path.
    fn start(&self, dll: &std::path::Path) -> bool;
    /// The bootstrap thread's way into Java, up to the window search. `game_starts`: Vigil is there before the game may be (the mod), and
    /// waits for it.
    fn attach(&self, game_starts: bool) -> Result<(), StartFailure>;
    /// Out of Java again, when the bootstrap ends after a successful attach.
    fn detach(&self);
    /// The runtime over the found window.
    fn initialize(&self, window: usize) -> bool;
    /// Asks Java to tell the runtime when the game ends. On the bootstrap thread.
    fn add_shutdown_hook(&self);
    /// From the bootstrap loop, every 50 ms.
    fn schedule_pump(&self);
    /// The game shows a frame.
    fn swap(&self, hdc: usize);
    /// A message for the game's window: its result when Vigil took it.
    fn window_message(&self, msg: u32, wparam: usize, lparam: isize) -> Option<isize>;
    /// One line on the channel's log.
    fn log(&self, channel: &str, line: &str);
    /// Around a piece of the platform's own work, for the runtime's tape.
    fn begin(&self, piece: Piece);
    fn end(&self, piece: Piece, answer: Answer);
}

/// Why [`Runtime::attach`] failed. Its log line is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartFailure {
    NoJvm,
    NoMinecraftClass,
    NotRetained,
    NoGetMinecraft,
}

/// The pieces of the platform's work that are on the tape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece {
    /// The bootstrap thread, whole.
    Bootstrap,
    Claim,
    FindWindow,
    InstallHooks,
    AddShutdownHook,
    EnsureHooks,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    None,
    Claimed(bool),
    Window(usize),
}
