//! What Vigil does when a match is over: "gg", and a reminder of the players whom the user confirmed and did not report. For that it
//! knows who was reported, from the menu, by a click on a line in the chat, or with a command that was typed.

use crate::host::RuntimePlayer;
use std::collections::VecDeque;
use vigil_formats::servers::{REPORT, REPORT_HYPIXEL, reason_of};

/// Who leaves a match earlier than this was hardly in it.
const SHORTEST_MS: f64 = 30_000.0;
/// After the end's announcements, and after the next world is there.
const REMIND_AFTER_MS: f64 = 2_000.0;
/// Later than this (the game was elsewhere in between) nobody knows what is meant.
const TOO_LATE_MS: f64 = 15_000.0;
/// Ends the chat field's text after a click that reports: no one types it by chance.
const CLICKED: &[u8] = b"   ";
const MOST_LINES: usize = 128;
const MOST_REPORTS: usize = 256;

/// Somebody whom the user confirmed, and what for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offender {
    pub name: Vec<u8>,
    pub reason: String,
}

#[derive(Debug)]
struct Reminder {
    due_ms: f64,
    server: Vec<u8>,
    /// Who was in the match that the user left; `None` while they are still there.
    left: Option<Vec<Offender>>,
}

#[derive(Debug, Default)]
pub struct AfterMatch {
    /// The match (by its number) whose end was heard, or that was left.
    over: u64,
    gg_due_ms: Option<f64>,
    reminder: Option<Reminder>,
    /// Who was reported, in small letters, and when.
    reported: Vec<(Vec<u8>, f64)>,
    /// The lines that a click in the chat may send, and whom they report.
    offered: VecDeque<(Vec<u8>, Vec<u8>)>,
}

/// The players of this match whom the user confirmed.
fn confirmed(players: &[RuntimePlayer]) -> Vec<Offender> {
    let here = |p: &&RuntimePlayer| p.confirmed && p.in_this_game && p.participant && !p.local && !p.exempt;
    let of = |p: &RuntimePlayer| {
        let first = String::from_utf8_lossy(&p.first_reason).into_owned();
        let reason = if first.is_empty() { "Cheating" } else { reason_of(&first) };
        Offender { name: p.name.clone(), reason: reason.into() }
    };
    players.iter().filter(here).map(of).collect()
}

impl AfterMatch {
    /// The server announced the end of match number `count`. `gg`: so long to wait before it is said.
    pub fn ended(&mut self, count: u64, server: &[u8], gg: Option<f64>, remind: bool, now: f64) {
        if self.over == count {
            return;
        }
        self.over = count;
        self.gg_due_ms = gg.map(|wait| now + wait);
        let due_ms = now + REMIND_AFTER_MS;
        self.reminder = remind.then(|| Reminder { due_ms, server: server.to_vec(), left: None });
    }

    /// The world changes: the lobby is no place for a "gg", and who was in the match has to be kept now. `playing`: the number and the
    /// start of the match, if there is one.
    pub fn left(
        &mut self,
        playing: Option<(u64, f64)>,
        server: &[u8],
        players: &[RuntimePlayer],
        remind: bool,
        now: f64,
    ) {
        self.gg_due_ms = None;
        if let Some(r) = &mut self.reminder {
            r.left.get_or_insert_with(|| confirmed(players));
        }
        let Some((count, _)) = playing.filter(|p| p.0 != self.over && now - p.1 >= SHORTEST_MS) else { return };
        self.over = count;
        let (due_ms, left) = (now + REMIND_AFTER_MS, Some(confirmed(players)));
        self.reminder = remind.then(|| Reminder { due_ms, server: server.to_vec(), left });
    }

    /// Whether "gg" is to be said now. Once.
    pub fn gg_due(&mut self, now: f64) -> bool {
        self.gg_due_ms.take_if(|due| now >= *due).is_some()
    }

    /// Whom to remind of now: confirmed, and not reported since Vigil started. On another server than theirs, nobody.
    pub fn to_remind(
        &mut self,
        server: &[u8],
        players: impl FnOnce() -> Vec<RuntimePlayer>,
        now: f64,
    ) -> Vec<Offender> {
        let Some(r) = self.reminder.take_if(|r| now >= r.due_ms) else { return Vec::new() };
        if r.server != server || now - r.due_ms > TOO_LATE_MS {
            return Vec::new();
        }
        let mut who = r.left.unwrap_or_else(|| confirmed(&players()));
        who.retain(|o| !self.is_reported(&o.name));
        who
    }

    pub fn note_report(&mut self, name: &[u8], now: f64) {
        if self.reported.len() >= MOST_REPORTS {
            self.reported.remove(0);
        }
        self.reported.push((name.to_ascii_lowercase(), now));
    }

    fn is_reported(&self, name: &[u8]) -> bool {
        self.reported.iter().any(|(n, _)| n.eq_ignore_ascii_case(name))
    }

    /// Who was reported, in small letters, and when.
    pub fn reported(&self) -> &[(Vec<u8>, f64)] {
        &self.reported
    }

    /// The text that a click writes into the chat field to report `name` with `line`.
    ///
    /// Minecraft sends what `run_command` holds by itself, and Vigil would never know of the report. So the click only writes the
    /// command; Vigil reads the field with every tick, sends it and remembers whom it was about.
    pub fn offer(&mut self, line: &[u8], name: &[u8]) -> Vec<u8> {
        if !self.offered.iter().any(|(l, _)| l == line) {
            self.offered.push_back((line.to_vec(), name.to_vec()));
            if self.offered.len() > MOST_LINES {
                self.offered.pop_front();
            }
        }
        [line, CLICKED].concat()
    }

    /// The line and the player of a click that reports, from the chat field's text.
    pub fn clicked(&self, chat_input: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
        let line = chat_input.strip_suffix(CLICKED)?;
        self.offered.iter().find(|(l, _)| l == line).cloned()
    }
}

/// Which of the players a typed command reports. `command`: the one of this server's profile.
pub fn typed_report(typed: &[u8], command: &str, players: &[RuntimePlayer]) -> Option<Vec<u8>> {
    let mut words = typed.split(u8::is_ascii_whitespace).filter(|w| !w.is_empty());
    let verb = words.next()?;
    let first = |of: &str| of.split(' ').next().unwrap_or_default().to_owned();
    let known = [first(command), first(REPORT), first(REPORT_HYPIXEL), "/watchdogreport".into()];
    if !known.iter().any(|k| verb.eq_ignore_ascii_case(k.as_bytes())) {
        return None;
    }
    words.find_map(|w| players.iter().find(|p| p.name.eq_ignore_ascii_case(w))).map(|p| p.name.clone())
}

/// What is sent for "gg" and "glhf" (`usual`, where the user's own message is empty). On Hypixel to everybody, not only to the own team.
pub fn say_line(message: &[u8], usual: &str, hypixel: bool) -> Vec<u8> {
    let text = String::from_utf8_lossy(message);
    let clean: String = text.chars().filter(|c| !c.is_control() && *c != '\u{a7}').collect();
    let clean = if clean.trim().is_empty() { usual } else { clean.trim() };
    let line = if hypixel && !clean.starts_with('/') { format!("/achat {clean}") } else { clean.to_owned() };
    line.chars().take(100).collect::<String>().into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn player(name: &str, confirmed: bool, reason: &str) -> RuntimePlayer {
        RuntimePlayer {
            key: name.into(),
            name: name.into(),
            entity_id: 1,
            present: true,
            local: false,
            participant: true,
            in_this_game: true,
            suspicion: 0.0,
            peak_suspicion: 0.0,
            scenes_seen: 1,
            prior_detections: 0,
            watched: false,
            confirmed,
            exempt: false,
            first_reason: reason.into(),
        }
    }

    fn people() -> Vec<RuntimePlayer> {
        vec![player("Quill", true, "Scaffold (Flat)"), player("Vale", false, ""), player("Ashen", true, "")]
    }

    fn names(of: &[Offender]) -> Vec<String> {
        of.iter().map(|o| format!("{} {}", String::from_utf8_lossy(&o.name), o.reason)).collect()
    }

    #[test]
    fn gg_is_said_once_and_only_in_the_match() {
        let mut a = AfterMatch::default();
        a.ended(1, b"s", Some(1000.0), false, 5000.0);
        assert!(!a.gg_due(5900.0));
        // "Winner:", "1st Killer", "Reward Summary": one end.
        a.ended(1, b"s", Some(1000.0), false, 5900.0);
        assert!(a.gg_due(6000.0) && !a.gg_due(6015.0));

        a.ended(2, b"s", Some(1000.0), false, 9000.0);
        a.left(None, b"s", &[], false, 9500.0);
        assert!(!a.gg_due(20_000.0), "the player is in the lobby");
        a.ended(3, b"s", None, false, 30_000.0);
        assert!(!a.gg_due(40_000.0), "it is off");
    }

    #[test]
    fn who_was_confirmed_and_not_reported_is_named_once() {
        let mut a = AfterMatch::default();
        a.note_report(b"ASHEN", 100.0);
        a.ended(1, b"s", None, true, 5000.0);
        assert!(a.to_remind(b"s", people, 6000.0).is_empty(), "too early");
        assert_eq!(names(&a.to_remind(b"s", people, 7000.0)), ["Quill Scaffold"]);
        assert!(a.to_remind(b"s", people, 7015.0).is_empty(), "once");
    }

    #[test]
    fn who_leaves_is_reminded_of_the_match_that_was_left() {
        let mut a = AfterMatch::default();
        a.left(Some((1, 0.0)), b"s", &people(), true, 60_000.0);
        let nobody = || -> Vec<RuntimePlayer> { Vec::new() };
        assert_eq!(names(&a.to_remind(b"s", nobody, 62_000.0)), ["Quill Scaffold", "Ashen Cheating"]);
        // Heard the end, and left before the reminder was due.
        a.ended(2, b"s", None, true, 90_000.0);
        a.left(Some((2, 70_000.0)), b"s", &people(), true, 90_500.0);
        assert_eq!(a.to_remind(b"s", nobody, 92_000.0).len(), 2);
        assert!(a.to_remind(b"s", nobody, 95_000.0).is_empty(), "the same match is not left again");
    }

    #[test]
    fn no_reminder_where_it_is_of_no_use() {
        let mut a = AfterMatch::default();
        a.left(Some((1, 0.0)), b"s", &people(), true, 60_000.0);
        assert!(a.to_remind(b"other", people, 62_000.0).is_empty(), "their server is another one");
        a.left(Some((2, 0.0)), b"s", &people(), true, 60_000.0);
        assert!(a.to_remind(b"s", people, 90_000.0).is_empty(), "much later");
        a.left(Some((3, 0.0)), b"s", &people(), true, 2_000.0);
        assert!(a.to_remind(b"s", people, 5_000.0).is_empty(), "the worlds before a match begins");
        a.left(Some((4, 0.0)), b"s", &people(), false, 60_000.0);
        assert!(a.to_remind(b"s", people, 62_000.0).is_empty(), "it is off");
    }

    #[test]
    fn a_click_reports_and_typing_does_not() {
        let mut a = AfterMatch::default();
        let text = a.offer(b"/report Quill Scaffold", b"Quill");
        assert_eq!(a.clicked(&text), Some((b"/report Quill Scaffold".to_vec(), b"Quill".to_vec())));
        for typed in
            ["", "   ", "/report Quill", "/report Quill Scaffold", "/report Quill Scaffold ", "/msg Quill hi   "]
        {
            assert_eq!(a.clicked(typed.as_bytes()), None, "{typed:?}");
        }
        for n in 0..500 {
            a.offer(format!("/report P{n}").as_bytes(), b"P");
        }
        assert_eq!(a.offered.len(), MOST_LINES);
    }

    #[test]
    fn typed_commands_that_report() {
        let of = |typed: &str| {
            typed_report(typed.as_bytes(), "/ticket new <player>", &people()).map(|n| String::from_utf8(n).unwrap())
        };
        for typed in ["/report quill", "/wdr Quill ka reach", "/WatchdogReport Quill", " /ticket new Quill"] {
            assert_eq!(of(typed).as_deref(), Some("Quill"), "{typed}");
        }
        for typed in ["", "/", "/report", "/report Somebody", "/msg Quill /report", "Quill /report", "/reportx Quill"] {
            assert_eq!(of(typed), None, "{typed}");
        }
    }

    #[test]
    fn what_is_said() {
        assert_eq!(say_line(b"gg", "gg", true), b"/achat gg");
        assert_eq!(say_line(b" good game ", "gg", false), b"good game");
        assert_eq!(say_line(b"", "glhf", false), b"glhf");
        assert_eq!(say_line("\u{a7}cgg\n".as_bytes(), "gg", false), b"cgg");
        assert_eq!(say_line(b"/shout gg", "gg", true), b"/shout gg");
        assert_eq!(say_line(&[b'g'; 300], "gg", true).len(), 100);
    }
}
