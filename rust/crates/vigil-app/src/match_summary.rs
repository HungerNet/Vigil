//! What a match came to, for the card after it: how long it was, whom Vigil flagged, and whom of them the user reported.

use vigil_detection::engine::Engine;
use vigil_detection::evidence::Text;
use vigil_detection::matchtracker::GamePhase;
use vigil_ui::widgets::format_clock;

use crate::host::{self, Host};
use crate::suspicion::{PlayerMarks, marks_of};

/// Who leaves a match earlier than this was hardly in it.
const SHORTEST_MS: f64 = 30_000.0;
/// The players of a match are counted this often.
const COUNT_EVERY_MS: f64 = 1000.0;

/// Somebody whom Vigil flagged in the match.
#[derive(Clone, Debug, Default)]
pub struct Flagged {
    pub key: Text,
    pub name: Text,
    /// The check that was surest.
    pub check: &'static str,
    pub confidence: f32,
    /// What that alert said.
    pub reasons: Vec<Text>,
    pub marks: PlayerMarks,
    pub reported: bool,
}

#[derive(Clone, Debug, Default)]
pub struct MatchSummary {
    /// When it began, on the engine's clock.
    pub from_ms: f64,
    pub mode: String,
    pub length_ms: f64,
    pub players: usize,
    /// The surest first.
    pub flagged: Vec<Flagged>,
    /// So many players were reported during the match, flagged or not.
    pub reported: usize,
}

impl MatchSummary {
    /// "8:32 · 16 players · BED WARS"
    pub fn headline(&self) -> String {
        let players = if self.players == 1 { "1 player".into() } else { format!("{} players", self.players) };
        let mode = if self.mode.is_empty() { String::new() } else { format!(" \u{b7} {}", self.mode) };
        format!("{} \u{b7} {players}{mode}", format_clock(self.length_ms / 1000.0))
    }

    /// "2 flagged · 1 reported"
    pub fn outcome(&self) -> String {
        let flagged =
            if self.flagged.is_empty() { "nobody flagged".into() } else { format!("{} flagged", self.flagged.len()) };
        if self.reported == 0 { flagged } else { format!("{flagged} \u{b7} {} reported", self.reported) }
    }
}

/// Follows the matches, and has a summary once for each.
#[derive(Debug, Default)]
pub struct Follower {
    /// The number of the match that is followed.
    count: u64,
    mode: String,
    players: usize,
    counted_at_ms: f64,
    /// The last match that was summed up, or that nothing is to be said about.
    done: u64,
}

impl Follower {
    /// Nothing is said about a match that this interface did not see from its beginning (it replaced one that failed).
    pub fn skip(&mut self, e: &Engine) {
        self.done = e.match_tracker().match_count();
    }

    /// The summary of a match that has just ended.
    pub fn follow(&mut self, e: &Engine, h: &mut dyn Host) -> Option<MatchSummary> {
        let (m, now) = (e.match_tracker(), e.last_time_ms());
        if m.phase() == GamePhase::Match {
            if self.count != m.match_count() {
                *self = Follower {
                    count: m.match_count(),
                    counted_at_ms: f64::MIN,
                    done: self.done,
                    ..Follower::default()
                };
            }
            if now - self.counted_at_ms >= COUNT_EVERY_MS {
                self.counted_at_ms = now;
                let here = e.session().players().iter().filter(|r| r.participant && e.in_this_game(r)).count();
                self.players = self.players.max(here);
                self.mode = String::from_utf8_lossy(e.context_detail()).into_owned();
            }
        }
        let (from, to) = (m.match_started_ms(), m.match_ended_ms());
        if self.count == 0 || self.count != m.match_count() || self.done == self.count || to <= from {
            return None;
        }
        self.done = self.count;
        // (An SMP is no match: Vigil only takes the time on it for one.)
        if to - from < SHORTEST_MS || self.mode == "SMP" {
            return None;
        }
        let reported = host::reported(h);
        let is_reported = |name: &[u8]| reported.iter().any(|(n, _)| n.eq_ignore_ascii_case(name));
        let mut flagged: Vec<Flagged> = Vec::new();
        for a in e.alerts().iter().filter(|a| a.time_ms >= from && a.time_ms <= to) {
            let i = flagged.iter().position(|f| f.key == a.player_key).unwrap_or_else(|| {
                flagged.push(Flagged {
                    key: a.player_key.clone(),
                    name: a.name.clone(),
                    marks: marks_of(e, h, &a.player_key),
                    reported: is_reported(&a.name),
                    ..Flagged::default()
                });
                flagged.len() - 1
            });
            if a.confidence > flagged[i].confidence {
                flagged[i].confidence = a.confidence;
                flagged[i].reasons = if a.reasons.is_empty() { vec![a.summary.clone()] } else { a.reasons.clone() };
                flagged[i].check =
                    usize::try_from(a.check).ok().and_then(|c| e.checks().get(c)).map_or("", |c| c.base.name);
            }
        }
        flagged.sort_by(|a, b| b.confidence.total_cmp(&a.confidence));
        let mut names: Vec<&[u8]> = reported.iter().filter(|(_, at)| *at >= from).map(|(n, _)| n.as_slice()).collect();
        names.sort_unstable();
        names.dedup();
        Some(MatchSummary {
            from_ms: from,
            mode: self.mode.clone(),
            length_ms: to - from,
            players: self.players,
            flagged,
            reported: names.len(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::NullHost;
    use vigil_detection::rules::Game;
    use vigil_detection::types::{GameContext, WorldFrame};

    /// Runs a match of `seconds`, then what ends it; the summaries that came.
    fn play(detail: &str, seconds: i64, end: impl Fn(&mut WorldFrame)) -> Vec<MatchSummary> {
        let (mut e, mut f, mut found) = (Engine::of(Game::V1_8_9), Follower::default(), Vec::new());
        for tick in 0..(seconds + 5) * 20 {
            let mut w = WorldFrame {
                tick,
                time_ms: 1000.0 + tick as f64 * 50.0,
                context: GameContext::InGame,
                context_detail: detail.into(),
                ..WorldFrame::default()
            };
            if tick == seconds * 20 {
                end(&mut w);
            }
            if tick > seconds * 20 && detail == "LEFT" {
                w.context = GameContext::Lobby;
            }
            e.on_frame(&w);
            found.extend(f.follow(&e, &mut NullHost));
        }
        found
    }

    #[test]
    fn a_match_has_one_summary() {
        let found = play("BED WARS", 90, |w| w.chat = vec![b"Winner: Red".to_vec(), b"1st Killer - Quill".to_vec()]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].headline(), "1:30 \u{b7} 0 players \u{b7} BED WARS");
        assert_eq!(found[0].outcome(), "nobody flagged");
    }

    #[test]
    fn also_when_the_player_leaves() {
        assert_eq!(play("LEFT", 90, |w| w.context = GameContext::Lobby).len(), 1);
    }

    #[test]
    fn not_a_short_one_and_not_an_smp() {
        assert!(play("BED WARS", 10, |w| w.chat = vec![b"Winner: Red".to_vec()]).is_empty());
        assert!(play("SMP", 90, |w| w.world_changed = true).is_empty());
        assert!(play("BED WARS", 90, |_| {}).is_empty(), "it goes on");
    }

    #[test]
    fn the_words() {
        let mut s = MatchSummary { length_ms: 61_000.0, players: 1, ..MatchSummary::default() };
        assert_eq!(s.headline(), "1:01 \u{b7} 1 player");
        s.flagged = vec![Flagged::default(); 2];
        s.reported = 1;
        assert_eq!(s.outcome(), "2 flagged \u{b7} 1 reported");
    }
}
