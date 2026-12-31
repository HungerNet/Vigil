//! Records matches by itself, for those who switched it on: when a recording begins, and when it ends. The files stay on this computer
//! (`replay_files`).

/// A match is over when it has not been going on for so long (ms): changing the world within one takes a moment.
const OVER_AFTER: f64 = 10_000.0;
/// Whether matches are kept to be watched in the game again, and how much room they get together (MB).
pub const FILMS: &str = "data.films";
pub const FILM_ROOM: &str = "data.filmRoom";
/// On an SMP too; and what is said in the chat.
pub const FILM_SMPS: &str = "data.filmSmps";
pub const FILM_CHAT: &str = "data.filmChat";
pub const USUAL_FILM_ROOM: f64 = 512.0;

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

/// Whether `text` is written as `form`, which has a 0 for each digit.
pub fn digits(text: &str, form: &str) -> bool {
    text.len() == form.len()
        && text.bytes().zip(form.bytes()).all(|(b, f)| if f == b'0' { b.is_ascii_digit() } else { b == f })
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
}
