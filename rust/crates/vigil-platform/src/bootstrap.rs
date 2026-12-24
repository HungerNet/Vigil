//! The thread `DllMain` starts, from the DLL's load to the game's end.
//!
//! 1. The runtime starts: data folder, log, tape.
//! 2. This runtime claims the game: a second one, of any version, would hook the same window twice.
//! 3. The runtime attaches to the game's JVM and finds Minecraft, retrying while the game finishes starting.
//! 4. The game's window; the runtime over it; the two hooks.
//! 5. Java is asked to say when the game ends.
//! 6. Every 50 ms the hooks are checked and the runtime schedules its client pump, so that Vigil runs on the client
//!    thread even when no frame is shown (menus, minimized).
//!
//! The Vigil mod has Java load the DLL while the game still starts (docs/plans/MOD.md). Then nobody waits for an answer, the
//! game's window may take its time, and a failure is a line in the log: no message box stands in the way of a game that
//! starts, and the DLL stays, because Java holds on to it.

use crate::input::InputHook;
use crate::present::PresentHook;
use crate::{Answer, Piece, Runtime, StartFailure, sys, window};
use vigil_handshake::{Claim, is_the_mods, publish_failure_reason, signal_launcher};

/// What the thread does when [`run`] returns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// Nothing of Vigil can be called any more: the DLL is unloaded.
    Unload,
    /// The runtime may have begun and its threads may run: the DLL stays. No hook is installed, the game goes on.
    Stay,
}

/// How often the window is looked for, every 100 ms: 45 s in a running game, 10 minutes in one that still loads its mods.
const LOOKS: u32 = 450;
const LOOKS_BY_MOD: u32 = 6000;

const COULD_NOT_START: &str = "Vigil could not start inside Minecraft.";

/// What the user reads.
fn message(failure: StartFailure) -> &'static str {
    match failure {
        StartFailure::NoJvm => "Vigil could not attach to the game's Java runtime.",
        StartFailure::NoMinecraftClass => {
            "Vigil could not find Minecraft after waiting for startup. Logs are in %LOCALAPPDATA%\\Vigil\\logs."
        }
        StartFailure::NotRetained => COULD_NOT_START,
        StartFailure::NoGetMinecraft => "Vigil does not support this Minecraft version.",
    }
}

/// `version` and `build` are this build's.
pub fn run(rt: &'static dyn Runtime, dll: &std::path::Path, version: &str, build: &str) -> End {
    let by_mod = is_the_mods(dll);
    let unload = if by_mod { End::Stay } else { End::Unload };
    // When `Vigil.exe` is waiting, it shows why in its own window; otherwise (the DLL loaded by hand) a message box is the
    // only way to tell the user.
    let tell = |user: &str| {
        if !by_mod && !signal_launcher("Failed") {
            sys::message_box(user);
        }
    };
    let report = |line: &str, user: &str| {
        rt.log("vigil", line);
        tell(user);
    };
    if !rt.start(dll) {
        // The DLL stays loaded: a later launch must not take it for a running Vigil.
        if let Ok(claim) = Claim::take(version, build, by_mod) {
            claim.failed();
        }
        report("startup failed: the runtime could not be started", COULD_NOT_START);
        return End::Stay;
    }
    // The bootstrap thread is the tape's thread 0: one entry that does not end while the game runs.
    rt.begin(Piece::Bootstrap);
    let ended = |how| {
        rt.end(Piece::Bootstrap, Answer::None);
        how
    };

    rt.begin(Piece::Claim);
    let claim = Claim::take(version, build, by_mod);
    if let Err(holder) = &claim {
        let running = if holder.known() { format!("Vigil {}", holder.version) } else { "Another Vigil runtime".into() };
        let why = format!("{running} is already running in this game. Restart the game to use Vigil {version}.");
        publish_failure_reason(sys::process_id(), &why);
        report(&format!("startup refused: {why}"), &why);
    }
    rt.end(Piece::Claim, Answer::Claimed(claim.is_ok()));
    let Ok(claim) = claim else { return ended(unload) };

    if let Err(failure) = rt.attach(by_mod) {
        claim.failed();
        tell(message(failure));
        return ended(unload);
    }

    rt.begin(Piece::FindWindow);
    let mut found = None;
    let looks = if by_mod { LOOKS_BY_MOD } else { LOOKS };
    for i in 1..=looks {
        found = window::find();
        if found.is_some() {
            break;
        }
        if i == 1 || i % 50 == 0 {
            rt.log("vigil", &format!("waiting for game window (attempt {i}/{looks})"));
        }
        sys::sleep(100);
    }
    rt.end(Piece::FindWindow, Answer::Window(found.unwrap_or(0) as usize));
    let Some(w) = found else {
        rt.detach();
        claim.failed();
        report(
            "startup failed: game window was not found after retries",
            "Vigil could not find the game window. Logs are in %LOCALAPPDATA%\\Vigil\\logs.",
        );
        return ended(unload);
    };
    if !rt.initialize(w as usize) {
        rt.detach();
        claim.failed();
        report("startup failed: the runtime could not initialize", COULD_NOT_START);
        return ended(End::Stay);
    }

    rt.begin(Piece::InstallHooks);
    let mut input = InputHook::install(rt, w);
    let mut present = PresentHook::install(rt);
    rt.log("vigil", "runtime initialized");
    rt.end(Piece::InstallHooks, Answer::None);
    rt.begin(Piece::AddShutdownHook);
    rt.add_shutdown_hook();
    rt.end(Piece::AddShutdownHook, Answer::None);

    loop {
        rt.begin(Piece::EnsureHooks);
        let now = sys::tick_count();
        input.ensure(now);
        present.ensure(now);
        rt.end(Piece::EnsureHooks, Answer::None);
        rt.schedule_pump();
        sys::sleep(50);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_users_messages_are_the_cpp_platforms() {
        assert_eq!(message(StartFailure::NotRetained), "Vigil could not start inside Minecraft.");
        assert_eq!(message(StartFailure::NoGetMinecraft), "Vigil does not support this Minecraft version.");
        assert!(message(StartFailure::NoMinecraftClass).ends_with(r"%LOCALAPPDATA%\Vigil\logs."));
    }
}
