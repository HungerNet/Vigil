//! Records matches by itself, for those who switched it on: what honest play looks like in a version of Minecraft decides when its checks leave
//! their trial. The files stay on this computer; the oldest make room for new ones.

use std::path::{Path, PathBuf};

pub const SETTING: &str = "data.recordMatches";

/// A match is over when it has not been going on for so long (ms): changing the world within one takes a moment.
const OVER_AFTER: f64 = 10_000.0;
/// One recording ends here at the latest: 45 minutes of client ticks, and bytes.
pub const MOST_FRAMES: i32 = 20 * 60 * 45;
pub const MOST_BYTES: u64 = 128 << 20;
/// All of them together may take so much (bytes).
const ROOM: u64 = 512 << 20;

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
}

impl MatchRecorder {
    /// What is to be done now. `recording`: some recording is running, also one that was started by hand.
    pub fn follow(&mut self, wanted: bool, in_match: bool, recording: bool, now: f64) -> Option<Order> {
        self.ours &= recording;
        self.since = if in_match { None } else { self.since.or(Some(now)) };
        let over = self.since.is_some_and(|since| now - since >= OVER_AFTER);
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

/// The name of a recording that this one made: nothing else is ever deleted.
pub fn name(stamp: &str) -> String {
    format!("match-{stamp}.vtrace")
}

fn is_one(file: &Path) -> bool {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    name.strip_prefix("match-").and_then(|n| n.strip_suffix(".vtrace")).is_some_and(|stamp| {
        stamp.len() == 15 && stamp.bytes().enumerate().all(|(i, b)| if i == 8 { b == b'-' } else { b.is_ascii_digit() })
    })
}

/// Which of these are to go, so that the rest and another one have room: the oldest first, by the time in their names.
fn too_many(mut files: Vec<(PathBuf, u64)>) -> Vec<PathBuf> {
    files.retain(|(file, _)| is_one(file));
    files.sort();
    let mut all: u64 = files.iter().map(|(_, bytes)| bytes).sum();
    let mut go = Vec::new();
    for (file, bytes) in files {
        if all + MOST_BYTES <= ROOM {
            break;
        }
        all -= bytes;
        go.push(file);
    }
    go
}

/// Deletes the oldest recordings of matches in `folder` when they take too much.
pub fn make_room(folder: &Path) {
    let Ok(all) = std::fs::read_dir(folder) else { return };
    let files = all.flatten().filter_map(|f| {
        let about = f.metadata().ok().filter(std::fs::Metadata::is_file)?;
        Some((f.path(), about.len()))
    });
    for file in too_many(files.collect()) {
        let _ = std::fs::remove_file(file);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_match_is_recorded_once() {
        let mut r = MatchRecorder::default();
        assert_eq!(r.follow(true, false, false, 0.0), None);
        assert_eq!(r.follow(true, true, false, 1e3), Some(Order::Start));
        assert_eq!(r.follow(true, true, true, 2e3), None);
        // For a moment nobody knows whether it goes on.
        assert_eq!(r.follow(true, false, true, 3e3), None);
        assert_eq!(r.follow(true, true, true, 9e3), None);
        assert_eq!(r.follow(true, false, true, 20e3), None);
        assert_eq!(r.follow(true, false, true, 30e3), Some(Order::Stop));
        assert_eq!(r.follow(true, false, false, 31e3), None);
        assert_eq!(r.follow(true, true, false, 40e3), Some(Order::Start), "the next one");
    }

    #[test]
    fn the_user_has_the_last_word() {
        let mut r = MatchRecorder::default();
        assert_eq!(r.follow(false, true, false, 0.0), None, "switched off");
        assert_eq!(r.follow(true, true, false, 1e3), Some(Order::Start), "switched on within the match");
        assert_eq!(r.follow(true, true, false, 2e3), None, "stopped by hand");
        assert_eq!(r.follow(true, true, true, 3e3), None);
        assert_eq!(r.follow(true, false, true, 4e3), None);
        assert_eq!(r.follow(true, false, true, 20e3), None, "the one that was started by hand goes on");
        // Such a one is running already when the match begins.
        assert_eq!(r.follow(true, true, true, 30e3), None);
        assert_eq!(r.follow(true, false, true, 50e3), None);
        assert_eq!(r.follow(true, true, false, 60e3), None, "still the same match");
        r = MatchRecorder::default();
        assert_eq!(r.follow(true, true, false, 0.0), Some(Order::Start));
        assert_eq!(r.follow(false, true, true, 1e3), Some(Order::Stop), "switched off");
    }

    #[test]
    fn only_its_own_recordings_make_room() {
        let mb = |name: &str, mb: u64| (PathBuf::from(name), mb << 20);
        let own = |day: u32| format!("t/{}", name(&format!("202612{day:02}-120000")));
        let some = |days: std::ops::RangeInclusive<u32>, size| {
            let mut all: Vec<_> = days.rev().map(|d| mb(&own(d), size)).collect();
            all.push(mb("t/trace-20261222-085523.vtrace", 400));
            all.push(mb("t/match-mine.vtrace", 400));
            all.push(mb("t/match-20261222-0855xx.vtrace", 400));
            all
        };
        assert_eq!(too_many(some(1..=6, 64)), Vec::<PathBuf>::new());
        assert_eq!(too_many(some(1..=8, 64)), [own(1), own(2)].map(PathBuf::from));
        assert_eq!(too_many(some(1..=1, 600)), [PathBuf::from(own(1))]);
    }
}
