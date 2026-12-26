//! The runtime as the platform calls it, and the platform as the runtime asks it. The platform's own work goes on the
//! runtime's tape here: the kinds, order and values of the records are those of the C++ platform, whose tapes must
//! replay on (P10_PLAN.md D13).

use std::path::Path;
use vigil_jni::record;
use vigil_jni::tape::{Value, tag, thread};
use vigil_jni::taps::{entry, platform as op};
use vigil_platform::{Answer, Piece, Runtime, StartFailure, input, present};
use vigil_runtime::game::bootstrap::fail;
use vigil_runtime::log;
use vigil_runtime::sys::entries::{self, Hooks};

#[derive(Debug)]
pub struct Joined;

const HOOKS: Hooks = Hooks {
    signal_launcher: || vigil_handshake::signal_launcher("Ready"),
    present_hook_slots: present::patched_slots,
    window_hook_active: input::is_reached,
    game_window: input::window,
};

impl Runtime for Joined {
    fn start(&self, dll: &Path) -> bool {
        entries::start(dll, HOOKS)
    }

    fn attach(&self, game_starts: bool) -> Result<(), StartFailure> {
        if game_starts {
            crate::wait::for_the_player();
        }
        entries::attach(game_starts).map_err(|code| match code {
            fail::JVM => StartFailure::NoJvm,
            fail::MINECRAFT_CLASS => StartFailure::NoMinecraftClass,
            fail::GET_MINECRAFT => StartFailure::NoGetMinecraft,
            _ => StartFailure::NotRetained,
        })
    }

    fn detach(&self) {
        entries::detach();
    }

    fn initialize(&self, window: usize) -> bool {
        vigil_runtime::names::note_title(&vigil_platform::sys::window_text(window as _));
        entries::initialize(window)
    }

    fn add_shutdown_hook(&self) {
        entries::add_shutdown_hook();
    }

    fn schedule_pump(&self) {
        entries::schedule_pump();
    }

    fn swap(&self, hdc: usize) {
        if !entries::draws_the_game() {
            return;
        }
        record::set_thread(thread::CLIENT);
        record::begin(tag::ENTRY, entry::SWAP_BUFFERS, vec![]);
        entries::swap(hdc);
        record::end(tag::ENTRY, vec![]);
    }

    fn window_message(&self, msg: u32, wparam: usize, lparam: isize) -> Option<isize> {
        record::set_thread(thread::CLIENT);
        record::begin_with(tag::ENTRY, entry::WINDOW_MESSAGE, |_| {
            vec![Value::U64(msg.into()), Value::U64(wparam as u64), Value::Long(lparam as i64)]
        });
        let taken = entries::window_message(msg, wparam, lparam);
        record::end_with(tag::ENTRY, |_| vec![Value::Bool(taken.is_some()), Value::Long(taken.unwrap_or(0) as i64)]);
        taken
    }

    fn log(&self, channel: &str, line: &str) {
        log::write(channel.as_bytes(), line.as_bytes());
    }

    fn begin(&self, piece: Piece) {
        if piece == Piece::Bootstrap {
            record::set_thread(thread::BOOTSTRAP);
        }
        let (tag, op) = on_tape(piece);
        record::begin(tag, op, vec![]);
    }

    fn end(&self, piece: Piece, answer: Answer) {
        let values = match answer {
            Answer::None => vec![],
            Answer::Claimed(ours) => vec![Value::Bool(ours)],
            Answer::Window(w) => vec![Value::U64(w as u64)],
        };
        record::end(on_tape(piece).0, values);
    }
}

fn on_tape(piece: Piece) -> (u8, u16) {
    match piece {
        Piece::Bootstrap => (tag::ENTRY, entry::BOOTSTRAP),
        Piece::Claim => (tag::PLATFORM, op::CLAIM_RUNTIME),
        Piece::FindWindow => (tag::PLATFORM, op::FIND_GAME_WINDOW),
        Piece::InstallHooks => (tag::PLATFORM, op::INSTALL_HOOKS),
        Piece::AddShutdownHook => (tag::PLATFORM, op::ADD_SHUTDOWN_HOOK),
        Piece::EnsureHooks => (tag::PLATFORM, op::ENSURE_HOOKS),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The codes of the C++ platform, and one that came after it.
    #[test]
    fn the_records_keep_their_codes() {
        let pieces = [
            Piece::Bootstrap,
            Piece::Claim,
            Piece::FindWindow,
            Piece::InstallHooks,
            Piece::AddShutdownHook,
            Piece::EnsureHooks,
        ];
        assert_eq!(pieces.map(on_tape), [(5, 1), (8, 5), (8, 6), (8, 7), (8, 10), (8, 8)]);
        assert_eq!((entry::WINDOW_MESSAGE, entry::SWAP_BUFFERS), (5, 6));
        assert_eq!((thread::BOOTSTRAP, thread::CLIENT), (0, 1));
    }
}
