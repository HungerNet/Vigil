//! Records matches by itself, for those who switched it on: what honest play looks like in a version of Minecraft decides when its checks leave
//! their beta. The files stay on this computer; the oldest make room for new ones.

use std::path::{Path, PathBuf};

pub const SETTING: &str = "data.recordMatches";

/// A match is over when it has not been going on for so long (ms): changing the world within one takes a moment.
const OVER_AFTER: f64 = 10_000.0;
/// Whether matches are kept to be watched in the game again, and how much room they get together (MB).
pub const FILMS: &str = "data.films";
pub const FILM_ROOM: &str = "data.filmRoom";
/// On an SMP too; and what is said in the chat.
pub const FILM_SMPS: &str = "data.filmSmps";
pub const FILM_CHAT: &str = "data.filmChat";
pub const USUAL_FILM_ROOM: f64 = 512.0;

/// How long and how large one recording may become, whoever began it (minutes, MB), and how much all recorded matches together (MB).
/// Without any limit a forgotten one would fill the disk.
pub const MINUTES: &str = "data.recordMinutes";
pub const SIZE: &str = "data.recordSize";
pub const ROOM: &str = "data.recordRoom";
pub const USUAL_MINUTES: f64 = 120.0;
pub const USUAL_SIZE: f64 = 512.0;
pub const USUAL_ROOM: f64 = 1024.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Start,
    Stop,
}

#[derive(Debug, Default)]
pub struct MatchRecorder {
    /// This match had its chance: whoever stops its recording by hand is not asked again.
    had: bool,
    /// The recording that runs is one of these.
    ours: bool,
    /// Since when no match is going on.
    since: Option<f64>,
    /// The match that was going on last, by its number.
    of: u64,
}

impl MatchRecorder {
    /// What is to be done now. `of`: the number of the match, if one is going on. `recording`: some recording is running, also one that was
    /// started by hand.
    pub fn follow(&mut self, wanted: bool, of: Option<u64>, recording: bool, now: f64) -> Option<Order> {
        self.ours &= recording;
        let in_match = of.is_some();
        self.since = if in_match { None } else { self.since.or(Some(now)) };
        // (Where the world stays the same, the next match may begin at once.)
        let another = of.is_some_and(|n| std::mem::replace(&mut self.of, n) != n) && self.had;
        let over = another || self.since.is_some_and(|since| now - since >= OVER_AFTER);
        self.had &= !over;
        if self.ours && (over || !wanted) {
            self.ours = false;
            return Some(Order::Stop);
        }
        if !wanted || !in_match || self.had {
            return None;
        }
        self.had = true;
        if recording {
            return None;
        }
        self.ours = true;
        Some(Order::Start)
    }
}

/// "20261229-184005" as people read it. (Windows takes no colon in a name.)
pub fn dated(stamp: &str) -> String {
    let part = |from: usize, to: usize| stamp.get(from..to).unwrap_or_default();
    format!("{}-{}-{} {}.{}.{}", part(0, 4), part(4, 6), part(6, 8), part(9, 11), part(11, 13), part(13, 15))
}

/// The name of a recording that this one made: nothing else is ever deleted.
pub fn name(stamp: &str) -> String {
    format!("{CHECK}{}{BY_ITSELF}", dated(stamp))
}

/// The same for a match that can be watched again (`film`).
pub fn film_name(stamp: &str) -> String {
    format!("{REPLAY}{}.vreplay", dated(stamp))
}

const REPLAY: &str = "Vigil replay ";
const CHECK: &str = "Vigil check recording ";
/// So ends one that was not started by hand.
const BY_ITSELF: &str = " match.vcheck";

/// The name of a check recording that somebody starts.
pub fn name_by_hand(stamp: &str) -> String {
    format!("{CHECK}{}.vcheck", dated(stamp))
}

/// Whether `text` is written as `form`, which has a 0 for each digit.
pub fn digits(text: &str, form: &str) -> bool {
    text.len() == form.len()
        && text.bytes().zip(form.bytes()).all(|(b, f)| if f == b'0' { b.is_ascii_digit() } else { b == f })
}

/// When such a recording was begun, as [`dated`] writes it, by its name.
pub fn begun(file: &Path) -> Option<String> {
    let name = file.file_name()?.to_str()?;
    let replay = name.strip_prefix(REPLAY).and_then(|n| n.strip_suffix(".vreplay"));
    let when = replay.or_else(|| name.strip_prefix(CHECK)?.strip_suffix(BY_ITSELF))?;
    digits(when, "0000-00-00 00.00.00").then(|| when.to_owned())
}

pub fn is_one(file: &Path) -> bool {
    begun(file).is_some()
}

/// Which of these are to go, so that the rest and another one have `room` bytes: the oldest first, by the time in their names.
fn too_many(mut files: Vec<(PathBuf, u64)>, room: u64) -> Vec<PathBuf> {
    files.retain(|(file, _)| is_one(file));
    files.sort();
    let mut all: u64 = files.iter().map(|(_, bytes)| bytes).sum();
    let mut go = Vec::new();
    for (file, bytes) in files {
        if all + room / 4 <= room {
            break;
        }
        all -= bytes;
        go.push(file);
    }
    go
}

/// Deletes the oldest recordings of matches in `folder` when they take more than `room` bytes, or nearly.
pub fn make_room(folder: &Path, room: u64) {
    let Ok(all) = std::fs::read_dir(folder) else { return };
    let files = all.flatten().filter_map(|f| {
        let about = f.metadata().ok().filter(std::fs::Metadata::is_file)?;
        Some((f.path(), about.len()))
    });
    for file in too_many(files.collect(), room) {
        let _ = std::fs::remove_file(file);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_match_is_recorded_once() {
        let mut r = MatchRecorder::default();
        assert_eq!(r.follow(true, None, false, 0.0), None);
        assert_eq!(r.follow(true, Some(1), false, 1e3), Some(Order::Start));
        assert_eq!(r.follow(true, Some(1), true, 2e3), None);
        // For a moment nobody knows whether it goes on.
        assert_eq!(r.follow(true, None, true, 3e3), None);
        assert_eq!(r.follow(true, Some(1), true, 9e3), None);
        assert_eq!(r.follow(true, None, true, 20e3), None);
        assert_eq!(r.follow(true, None, true, 30e3), Some(Order::Stop));
        assert_eq!(r.follow(true, None, false, 31e3), None);
        assert_eq!(r.follow(true, Some(1), false, 40e3), Some(Order::Start), "the next one");
        // One in the same world, before the last one was over for long.
        assert_eq!(r.follow(true, None, true, 50e3), None);
        assert_eq!(r.follow(true, Some(2), true, 52e3), Some(Order::Stop));
        assert_eq!(r.follow(true, Some(2), false, 52.1e3), Some(Order::Start));
        assert_eq!(r.follow(true, Some(2), true, 60e3), None);
    }

    #[test]
    fn the_user_has_the_last_word() {
        let mut r = MatchRecorder::default();
        assert_eq!(r.follow(false, Some(1), false, 0.0), None, "switched off");
        assert_eq!(r.follow(true, Some(1), false, 1e3), Some(Order::Start), "switched on within the match");
        assert_eq!(r.follow(true, Some(1), false, 2e3), None, "stopped by hand");
        assert_eq!(r.follow(true, Some(1), true, 3e3), None);
        assert_eq!(r.follow(true, None, true, 4e3), None);
        assert_eq!(r.follow(true, None, true, 20e3), None, "the one that was started by hand goes on");
        // Such a one is running already when the match begins.
        assert_eq!(r.follow(true, Some(1), true, 30e3), None);
        assert_eq!(r.follow(true, None, true, 50e3), None);
        assert_eq!(r.follow(true, Some(1), false, 60e3), None, "still the same match");
        r = MatchRecorder::default();
        assert_eq!(r.follow(true, Some(1), false, 0.0), Some(Order::Start));
        assert_eq!(r.follow(false, Some(1), true, 1e3), Some(Order::Stop), "switched off");
    }

    #[test]
    fn only_its_own_recordings_make_room() {
        let mb = |name: &str, mb: u64| (PathBuf::from(name), mb << 20);
        let own = |day: u32| format!("t/{}", name(&format!("202612{day:02}-120000")));
        let some = |days: std::ops::RangeInclusive<u32>, size| {
            let mut all: Vec<_> = days.rev().map(|d| mb(&own(d), size)).collect();
            all.push(mb(&format!("t/{}", name_by_hand("20261222-085523")), 400));
            all.push(mb("t/Vigil check recording mine match.vcheck", 400));
            all.push(mb("t/Vigil check recording 2026-12-22 08.55.xx match.vcheck", 400));
            all
        };
        let too_many = |files| too_many(files, 512 << 20);
        assert_eq!(too_many(some(1..=6, 64)), Vec::<PathBuf>::new());
        assert_eq!(too_many(some(1..=8, 64)), [own(1), own(2)].map(PathBuf::from));
        assert_eq!(too_many(some(1..=1, 600)), [PathBuf::from(own(1))]);
    }

    #[test]
    fn names_say_when() {
        assert_eq!(film_name("20261229-184005"), "Vigil replay 2026-12-29 18.40.05.vreplay");
        assert_eq!(name("20261229-184005"), "Vigil check recording 2026-12-29 18.40.05 match.vcheck");
        for file in [film_name("20261229-184005"), name("20261229-184005")] {
            assert_eq!(begun(Path::new(&file)).as_deref(), Some("2026-12-29 18.40.05"));
        }
        for file in [
            name_by_hand("20261229-184005").as_str(),
            "Vigil replay 2026-12-29 18.40.vreplay",
            "Vigil replay mine.vreplay",
        ] {
            assert!(!is_one(Path::new(file)), "{file}");
        }
    }
}
