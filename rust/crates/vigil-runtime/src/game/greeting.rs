//! "glhf" as a match begins. Vigil has to have seen it begin: who joins a game that is under way, or comes back to one, says nothing.

use vigil_formats::trace::GameContext;

/// The same beginning is often announced more than once.
const ONE_BEGINNING_MS: f64 = 60_000.0;
/// Somebody who comes into an arena has their armor on so long (ms), and nobody but the opponent in sight. (In recordings of PvP Club it is on
/// within a tick, in a lobby never; the opponent is 95 blocks away, and is seen 5 to 15 seconds later.)
const DRESSED_MS: f64 = 1_000.0;

#[derive(Debug, Default)]
pub struct Greeting {
    /// This world was the waiting room of a game.
    waited: bool,
    /// A match was seen in this world.
    played: bool,
    /// The user stands there with their armor on, since then.
    dressed_ms: Option<f64>,
    greeted_ms: Option<f64>,
    due_ms: Option<f64>,
}

impl Greeting {
    /// Where the player is, with every tick. The waiting room that becomes the game is a beginning. On a server for matches (`pvp`), which
    /// may have no waiting room, the first that is seen of a match is one too. `wait`: so long until it is said; `None`: it is off.
    pub fn place(&mut self, context: GameContext, pvp: bool, wait: Option<f64>, now: f64) {
        match context {
            GameContext::Pregame => self.waited = true,
            GameContext::InGame => {
                let first = !std::mem::replace(&mut self.played, true);
                if std::mem::take(&mut self.waited) || pvp && first {
                    self.begins(wait, now);
                }
            }
            _ => {}
        }
    }

    /// No match was seen in this world yet.
    pub fn is_open(&self) -> bool {
        !self.played
    }

    /// On a server for matches: whether the user has armor on with at most one other player around, which is an arena.
    pub fn dressed(&mut self, dressed: bool, wait: Option<f64>, now: f64) {
        if !dressed {
            self.dressed_ms = None;
        } else if now - *self.dressed_ms.get_or_insert(now) >= DRESSED_MS && !self.played {
            self.announced(wait, now);
        }
    }

    /// The server's word that the match begins.
    pub fn announced(&mut self, wait: Option<f64>, now: f64) {
        self.played = true;
        self.waited = false;
        self.begins(wait, now);
    }

    fn begins(&mut self, wait: Option<f64>, now: f64) {
        if self.greeted_ms.is_some_and(|then| now - then < ONE_BEGINNING_MS) {
            return;
        }
        self.greeted_ms = Some(now);
        self.due_ms = wait.map(|wait| now + wait);
    }

    /// The match is over. The next one may begin in the same world.
    pub fn ended(&mut self) {
        (self.greeted_ms, self.due_ms) = (None, None);
    }

    pub fn world_changed(&mut self) {
        *self = Greeting::default();
    }

    /// Whether it is to be said now. Once.
    pub fn due(&mut self, now: f64) -> bool {
        self.due_ms.take_if(|due| now >= *due).is_some()
    }
}

/// "Match started!", "[Duels] The game has begun". Only a line that says nothing else: players write these words too.
pub fn announces_start(clean_line: &[u8]) -> bool {
    const WORDS: [&str; 6] =
        ["match started", "match has started", "match has begun", "game started", "game has started", "game has begun"];
    let line = String::from_utf8_lossy(clean_line).to_lowercase();
    let mut line = line.trim();
    if let Some((_, rest)) = line.strip_prefix('[').and_then(|l| l.split_once(']')) {
        line = rest;
    }
    let line = line.trim_start_matches(|c: char| !c.is_alphanumeric());
    let line = ["the ", "your "].iter().find_map(|w| line.strip_prefix(w)).unwrap_or(line);
    WORDS.iter().filter_map(|w| line.strip_prefix(w)).any(|rest| rest.is_empty() || rest.starts_with(['!', '.']))
}

/// "Opponent: Quill", with a sign after it: Cat PvP's words as a duel begins.
pub fn named_opponent(clean_line: &[u8]) -> Option<&[u8]> {
    let name = clean_line.trim_ascii().strip_prefix(b"Opponent: ")?.split(|&c| c == b' ').next()?;
    let is_name = (3..=16).contains(&name.len()) && name.iter().all(|&c| c.is_ascii_alphanumeric() || c == b'_');
    is_name.then_some(name)
}

/// "The game starts in 1 second!": the last line of a countdown.
pub fn announces_last_second(clean_line: &[u8]) -> bool {
    let line = String::from_utf8_lossy(clean_line).to_lowercase();
    let line = line.trim().trim_end_matches(['!', '.']);
    let line = line.strip_prefix("the ").unwrap_or(line);
    ["game", "match"].iter().filter_map(|w| line.strip_prefix(w)).any(|rest| {
        let rest = rest.trim_start_matches(" is").trim_start();
        ["starts in", "starting in", "begins in"]
            .iter()
            .any(|w| rest.strip_prefix(w).is_some_and(|n| matches!(n.trim(), "1 second" | "1 seconds" | "1s" | "1")))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use GameContext::{InGame, Lobby, Pregame, Unknown};

    #[test]
    fn a_waiting_room_that_becomes_the_game() {
        let mut g = Greeting::default();
        g.place(Pregame, false, Some(1000.0), 0.0);
        g.place(Unknown, false, Some(1000.0), 50.0);
        g.place(InGame, false, Some(1000.0), 100.0);
        assert!(!g.due(1000.0));
        assert!(g.due(1100.0) && !g.due(1150.0));
        g.place(InGame, false, Some(1000.0), 200_000.0);
        assert!(!g.due(300_000.0), "once a match");
    }

    #[test]
    fn the_last_second_of_a_countdown() {
        for yes in ["The game starts in 1 second!", " Match starting in 1s", "the match begins in 1 seconds."] {
            assert!(announces_last_second(yes.as_bytes()), "{yes}");
        }
        for no in
            ["The game starts in 10 seconds!", "Kestrel: The game starts in 1 second!", "The game starts in 1 minute!"]
        {
            assert!(!announces_last_second(no.as_bytes()), "{no}");
        }
        // The sidebar changes after it: that is the same beginning.
        let mut g = Greeting::default();
        g.place(Pregame, false, Some(0.0), 0.0);
        g.announced(Some(1000.0), 100.0);
        g.place(Pregame, false, Some(0.0), 600.0);
        assert!(!g.due(1050.0) && g.due(1100.0));
        g.place(InGame, false, Some(0.0), 1400.0);
        assert!(!g.due(1500.0));
    }

    #[test]
    fn a_game_under_way_is_not_greeted() {
        let mut g = Greeting::default();
        g.place(InGame, false, Some(0.0), 0.0);
        assert!(!g.due(100.0), "joined, or come back");
        g.place(Pregame, false, Some(0.0), 200.0);
        g.world_changed();
        g.place(Lobby, false, Some(0.0), 300.0);
        g.place(InGame, false, Some(0.0), 400.0);
        assert!(!g.due(500.0), "the waiting room was another world");
    }

    #[test]
    fn not_after_the_match_or_in_another_world_or_when_off() {
        let begun = |wait| {
            let mut g = Greeting::default();
            g.place(Pregame, false, wait, 0.0);
            g.place(InGame, false, wait, 0.0);
            g
        };
        let mut g = begun(Some(1000.0));
        g.world_changed();
        assert!(!g.due(2000.0));
        let mut g = begun(Some(1000.0));
        g.ended();
        assert!(!g.due(2000.0));
        assert!(!begun(None).due(2000.0));
    }

    #[test]
    fn servers_for_matches() {
        let mut g = Greeting::default();
        g.place(InGame, true, Some(0.0), 0.0);
        assert!(g.due(0.0), "the first hit");
        g.ended();
        g.place(InGame, true, Some(0.0), 50.0);
        assert!(!g.due(50.0), "the same match, over");
        g.announced(Some(0.0), 9000.0);
        assert!(g.due(9000.0), "the next one in the same world");
        g.announced(Some(0.0), 9100.0);
        assert!(!g.due(9100.0), "said twice by the server");

        g.world_changed();
        g.announced(Some(0.0), 10_000.0);
        assert!(g.due(10_000.0));
        g.place(InGame, true, Some(0.0), 99_000.0);
        assert!(!g.due(99_000.0), "the first hit, long after the server's word");
    }

    #[test]
    fn armor_on_in_an_arena() {
        let mut g = Greeting::default();
        g.dressed(true, Some(0.0), 0.0);
        g.dressed(false, Some(0.0), 500.0);
        g.dressed(true, Some(0.0), 600.0);
        g.dressed(true, Some(0.0), 1500.0);
        assert!(!g.due(1500.0), "not for long enough");
        g.dressed(true, Some(0.0), 1600.0);
        assert!(g.due(1600.0) && !g.is_open());
        g.place(InGame, true, Some(0.0), 90_000.0);
        assert!(!g.due(90_000.0), "the first hit");
        g.ended();
        g.dressed(true, Some(0.0), 99_000.0);
        assert!(!g.due(99_000.0), "still there after the match");
        g.world_changed();
        g.dressed(true, Some(0.0), 100_000.0);
        g.dressed(true, Some(0.0), 101_000.0);
        assert!(g.due(101_000.0), "the next arena");
    }

    #[test]
    fn a_named_opponent() {
        assert_eq!(named_opponent(" Opponent: Quill_7 \u{2139}".as_bytes()), Some(&b"Quill_7"[..]));
        for no in
            ["Quill: Opponent: Kestrel", "Opponent: ", "Opponent: \u{2139}", "Found opponent! Duel will start soon."]
        {
            assert_eq!(named_opponent(no.as_bytes()), None, "{no}");
        }
    }

    #[test]
    fn the_servers_word() {
        for line in [
            "Match started!",
            "The match has started.",
            "[Duels] The game has begun",
            "\u{bb} Your game started! Fight!",
        ] {
            assert!(announces_start(line.as_bytes()), "{line}");
        }
        for line in [
            "",
            "Quill: match started!",
            "<Quill> the game has started",
            "[VIP] Quill \u{bb} match started",
            "The match starts in 5 seconds!",
            "Match started 3 minutes ago",
            "Game started by Quill",
            "A new game has started!",
        ] {
            assert!(!announces_start(line.as_bytes()), "{line}");
        }
    }
}
