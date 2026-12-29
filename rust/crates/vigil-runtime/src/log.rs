//! The runtime's one log writer: each channel writes to `<data>/logs/<channel>.log`, rotated to `<channel>.log.old` above 4 MB; the
//! newest 200 lines of all channels are kept in memory for the Status page.
//!
//! The platform's lines come in through the trait `vigil_platform::Runtime`. A line is `YYYY-MM-DD HH:MM:SS  message\n` in the file
//! and `HH:MM:SS  channel  message` in memory, both in local time. Channels and messages are bytes: a player's name need not be
//! UTF-8.

use crate::sys;
use std::collections::VecDeque;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use vigil_jni::record;
use vigil_jni::tape::{Value, tag};
use vigil_jni::taps::log as ops;

/// Above this size a channel's file is rotated before the next line.
pub const MAX_LOG_BYTES: u64 = 4 * 1024 * 1024;
/// Lines kept in memory.
pub const RECENT_LINES: usize = 200;

struct State {
    dir: Option<PathBuf>,
    recent: VecDeque<Vec<u8>>,
}

/// Serializes the tests that touch the process-wide log (they run in parallel otherwise).
#[cfg(test)]
pub(crate) static TEST_LOCK: Mutex<()> = Mutex::new(());

static STATE: Mutex<State> = Mutex::new(State { dir: None, recent: VecDeque::new() });

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// `log::init`: the folder the channels write to (created if missing). An empty folder keeps lines in
/// memory only.
pub fn init(dir: &Path) {
    let mut st = state();
    st.dir = Some(dir.to_path_buf());
    if !dir.as_os_str().is_empty() {
        let _ = std::fs::create_dir_all(dir);
    }
}

/// `log::directory`.
pub fn directory() -> PathBuf {
    state().dir.clone().unwrap_or_default()
}

fn two(out: &mut Vec<u8>, v: u16) {
    out.push(b'0' + (v / 10 % 10) as u8);
    out.push(b'0' + (v % 10) as u8);
}

/// `HH:MM:SS` (`%H:%M:%S`).
fn clock_text(t: &sys::LocalTime) -> Vec<u8> {
    let mut out = Vec::with_capacity(8);
    two(&mut out, t.hour);
    out.push(b':');
    two(&mut out, t.minute);
    out.push(b':');
    two(&mut out, t.second);
    out
}

/// `YYYY-MM-DD HH:MM:SS` (`%Y-%m-%d %H:%M:%S`).
fn stamp_text(t: &sys::LocalTime) -> Vec<u8> {
    let mut out = format!("{:04}-", t.year).into_bytes();
    two(&mut out, t.month);
    out.push(b'-');
    two(&mut out, t.day);
    out.push(b' ');
    out.extend_from_slice(&clock_text(t));
    out
}

/// The file of `channel` in `dir`.
fn channel_path(dir: &Path, channel: &[u8]) -> PathBuf {
    let mut name = String::from_utf8_lossy(channel).into_owned();
    name.push_str(".log");
    dir.join(name)
}

/// `log::write`: one line on `channel`.
pub fn write(channel: &[u8], message: &[u8]) {
    record::exchange(
        tag::LOG,
        ops::WRITE,
        vec![Value::Bytes(channel.to_vec()), Value::Bytes(message.to_vec())],
        || {
            line(channel, message, true);
            vec![]
        },
    );
    if record::replaying() {
        replayed(channel, message);
    }
}

/// Strict replay: the tape answers the write, so the line is only kept in memory (the Status page reads
/// it back). The tape has no wall clock: the stamp is [`REPLAY_STAMP`].
pub fn replayed(channel: &[u8], message: &[u8]) {
    keep(&mut state(), REPLAY_STAMP, channel, message);
}

/// The stamp of a line kept during a replay.
pub const REPLAY_STAMP: &[u8] = b"00:00:00";

fn keep(st: &mut State, stamp: &[u8], channel: &[u8], message: &[u8]) {
    st.recent.push_back([stamp, b"  ", channel, b"  ", message].concat());
    while st.recent.len() > RECENT_LINES {
        st.recent.pop_front();
    }
}

/// A line that is not on the tape: what became of a sound, what Discord said. While a tape is recorded it goes to the file alone, for the
/// Status page shows the lines in memory, and a replay would have others there.
pub(crate) fn write_line(channel: &[u8], message: &[u8]) {
    line(channel, message, !record::active());
}

fn line(channel: &[u8], message: &[u8], shown: bool) {
    let mut st = state();
    let now = sys::local_time();
    if shown {
        keep(&mut st, &clock_text(&now), channel, message);
    }
    let Some(dir) = st.dir.as_ref().filter(|d| !d.as_os_str().is_empty()) else { return };
    let path = channel_path(dir, channel);
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX_LOG_BYTES) {
        let mut old = path.clone().into_os_string();
        old.push(".old");
        let _ = std::fs::remove_file(&old);
        let _ = std::fs::rename(&path, &old);
    }
    let Ok(mut out) = std::fs::OpenOptions::new().append(true).create(true).open(&path) else { return };
    let mut text = stamp_text(&now);
    text.extend_from_slice(b"  ");
    text.extend_from_slice(message);
    text.push(b'\n');
    let _ = out.write_all(&text);
}

/// `log::recent`: the newest `max` lines, newest last.
pub fn recent(max: usize) -> Vec<Vec<u8>> {
    let st = state();
    let n = max.min(st.recent.len());
    st.recent.iter().skip(st.recent.len() - n).cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stamps_are_zero_padded() {
        let t = sys::LocalTime { year: 2026, month: 3, day: 7, hour: 4, minute: 5, second: 9 };
        assert_eq!(stamp_text(&t), b"2026-03-07 04:05:09");
        assert_eq!(clock_text(&t), b"04:05:09");
    }

    // The one test that touches the process-wide state (tests run in parallel).
    #[test]
    fn writes_rotates_and_keeps_recent_lines() {
        let _serial = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("vigil-runtime-log-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        init(&dir);
        assert_eq!(directory(), dir);
        write(b"vigil", b"first \xff line");
        write(b"runtime", b"second");
        let text = std::fs::read(dir.join("vigil.log")).unwrap();
        assert_eq!(text.len(), 19 + 2 + 12 + 1);
        assert!(text.ends_with(b"  first \xff line\n"));
        let lines = recent(2); // other tests' lines may precede these (the buffer is the process's)
        assert!(lines[0].ends_with(b"  vigil  first \xff line"));
        assert!(lines[1].ends_with(b"  runtime  second"));
        assert_eq!(recent(1).len(), 1);

        // Above 4 MB the file moves to .old before the next line.
        std::fs::write(dir.join("big.log"), vec![b'x'; MAX_LOG_BYTES as usize + 1]).unwrap();
        write(b"big", b"after");
        assert_eq!(std::fs::metadata(dir.join("big.log.old")).unwrap().len(), MAX_LOG_BYTES + 1);
        assert_eq!(std::fs::read(dir.join("big.log")).unwrap().len(), 19 + 2 + 5 + 1);

        // What is not on a tape is shown as well, but not while one is recorded: a replay would show other lines.
        write_line(b"vigil", b"sound: before");
        assert!(recent(1)[0].ends_with(b"sound: before"));
        record::start(&dir.join("a.vtape"), "{}", 1 << 20, 60_000).unwrap();
        write_line(b"vigil", b"sound: meanwhile");
        write(b"vigil", b"on the tape");
        record::stop("done");
        let lines = recent(2);
        assert!(lines[0].ends_with(b"sound: before") && lines[1].ends_with(b"on the tape"));
        let text = std::fs::read(dir.join("vigil.log")).unwrap();
        assert!(text.windows(16).any(|w| w == b"sound: meanwhile"), "the file has it all the same");

        for _ in 0..RECENT_LINES + 10 {
            write(b"x", b"y");
        }
        assert_eq!(recent(usize::MAX).len(), RECENT_LINES);
        init(Path::new(""));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
