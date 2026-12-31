//! What Discord shows of the game (`discord.rs`), while the player has that switched on.
//!
//! Friends, and whoever else may see the player's profile, read this. So it never has a player's name, and nothing that says where somebody
//! plays unless everybody knows that place: a server is named if Vigil itself knows it, never by its address or by the name that the player gave
//! it, and what is played only where it is one of Hypixel's games.

use crate::discord::Activity;
use vigil_formats::trace::GameContext;

pub const ON: &str = "discord.presence";
pub const GAME: &str = "discord.game";
pub const NUMBERS: &str = "discord.numbers";

/// Where the player is and what goes on there, as the runtime knows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scene<'a> {
    /// "1.8.9".
    pub minecraft: &'a str,
    pub in_world: bool,
    /// It is the world of a recorded match.
    pub replay: bool,
    /// The server's address; empty in a world of one's own.
    pub address: &'a [u8],
    pub hypixel: bool,
    pub context: GameContext,
    /// The sidebar's title.
    pub title: &'a [u8],
    pub in_match: bool,
    /// The other players in this match, and those of them of whom Vigil has warned.
    pub players: usize,
    pub flagged: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shares {
    /// Which server, and what is played.
    pub game: bool,
    /// How many players there are, and how many are flagged.
    pub numbers: bool,
}

/// Hypixel's games as its sidebar has them, and their names. The title may have more behind it ("SKYBLOCK CO-OP").
const GAMES: [(&str, &str); 20] = [
    ("ARCADE GAMES", "Arcade Games"),
    ("ARENA BRAWL", "Arena Brawl"),
    ("BED WARS", "Bed Wars"),
    ("BLITZ SG", "Blitz SG"),
    ("BUILD BATTLE", "Build Battle"),
    ("COPS AND CRIMS", "Cops and Crims"),
    ("DUELS", "Duels"),
    ("MEGA WALLS", "Mega Walls"),
    ("MURDER MYSTERY", "Murder Mystery"),
    ("PAINTBALL", "Paintball"),
    ("QUAKECRAFT", "Quakecraft"),
    ("SKYBLOCK", "SkyBlock"),
    ("SKYWARS", "SkyWars"),
    ("SMASH HEROES", "Smash Heroes"),
    ("THE HYPIXEL PIT", "The Pit"),
    ("THE WALLS", "The Walls"),
    ("TNT GAMES", "TNT Games"),
    ("UHC CHAMPIONS", "UHC Champions"),
    ("WARLORDS", "Warlords"),
    ("WOOL WARS", "Wool Wars"),
];

fn game_of(title: &[u8]) -> Option<&'static str> {
    let title = String::from_utf8_lossy(title);
    let title = title.trim();
    GAMES.iter().find(|(shown, _)| title.starts_with(shown)).map(|&(_, name)| name)
}

/// What to show. `since`: when the match began, or else the game.
pub fn activity(scene: &Scene<'_>, shares: Shares, since: i64) -> Activity {
    let version = format!("Minecraft {}", scene.minecraft);
    let mut state = Vec::new();
    let mut details = version.clone();
    if shares.game {
        if scene.replay {
            state.push("Watching a replay".into());
        } else if scene.hypixel {
            details = game_of(scene.title).map_or_else(|| "Hypixel".into(), |game| format!("Hypixel \u{b7} {game}"));
            state.push(match scene.context {
                GameContext::Lobby => "In a lobby".into(),
                GameContext::Pregame => "Waiting for the match".into(),
                GameContext::Replay => "Watching a replay".into(),
                _ if scene.in_match => "In a match".into(),
                _ => version,
            });
        } else {
            let known = vigil_formats::servers::well_known(scene.address);
            state.push(match known {
                Some(name) => name,
                None if !scene.address.is_empty() => "On a server".into(),
                None if scene.in_world => "Singleplayer".into(),
                None => "In the menus".into(),
            });
        }
    }
    if shares.numbers && scene.in_match && scene.players > 0 {
        let s = if scene.players == 1 { "" } else { "s" };
        state.push(format!("{} player{s} watched, {} flagged", scene.players, scene.flagged));
    }
    Activity { details, state: state.join(" \u{b7} "), since }
}

/// Follows the game for it.
#[derive(Debug, Default)]
pub struct Presence {
    looked_ms: f64,
    /// When there was a frame of a world last.
    world_ms: Option<f64>,
    /// The match's number, and whom Vigil has warned of in it.
    of_match: u64,
    flagged: Vec<Vec<u8>>,
    /// What the time counts from: which match (0: none), and when it began.
    since: Option<(u64, i64)>,
}

impl Presence {
    /// A second is soon enough for this.
    pub fn due(&mut self, now: f64) -> bool {
        let due = now - self.looked_ms >= 1000.0;
        if due {
            self.looked_ms = now;
        }
        due
    }
    pub fn in_world(&mut self, now: f64) {
        self.world_ms = Some(now);
    }
    /// A world has twenty frames a second, but for one that is loading, or is paused.
    pub fn is_in_world(&self, now: f64) -> bool {
        self.world_ms.is_some_and(|then| now - then < 3000.0)
    }
    /// Vigil warns of a player.
    pub fn flag(&mut self, of_match: u64, player: &[u8]) {
        self.follow(of_match);
        if !self.flagged.iter().any(|k| k == player) {
            self.flagged.push(player.to_vec());
        }
    }
    pub fn flagged(&mut self, of_match: u64) -> usize {
        self.follow(of_match);
        self.flagged.len()
    }
    fn follow(&mut self, of_match: u64) {
        if std::mem::replace(&mut self.of_match, of_match) != of_match {
            self.flagged.clear();
        }
    }
    /// When it began, in seconds since 1970, `ago_ms` before `epoch_s`. It stays the same for a match (`None`: outside of one).
    pub fn since(&mut self, of_match: Option<u64>, ago_ms: f64, epoch_s: i64) -> i64 {
        let of = of_match.unwrap_or(0);
        match self.since {
            Some((known, at)) if known == of => at,
            _ => {
                let at = epoch_s - (ago_ms.max(0.0) / 1000.0) as i64;
                self.since = Some((of, at));
                at
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: Shares = Shares { game: true, numbers: true };

    fn lines(scene: &Scene<'_>, shares: Shares) -> (String, String) {
        let a = activity(scene, shares, 7);
        assert_eq!(a.since, 7);
        (a.details, a.state)
    }
    fn is(got: (String, String), details: &str, state: &str) {
        assert_eq!((got.0.as_str(), got.1.as_str()), (details, state));
    }

    fn a_match<'a>() -> Scene<'a> {
        Scene {
            minecraft: "1.8.9",
            in_world: true,
            replay: false,
            address: b"mc.hypixel.net",
            hypixel: true,
            context: GameContext::InGame,
            title: b"BED WARS",
            in_match: true,
            players: 15,
            flagged: 2,
        }
    }

    #[test]
    fn a_match_with_as_much_as_the_player_shares() {
        let m = a_match();
        is(lines(&m, ALL), "Hypixel \u{b7} Bed Wars", "In a match \u{b7} 15 players watched, 2 flagged");
        is(lines(&m, Shares { numbers: false, ..ALL }), "Hypixel \u{b7} Bed Wars", "In a match");
        is(lines(&m, Shares { game: false, ..ALL }), "Minecraft 1.8.9", "15 players watched, 2 flagged");
        is(lines(&m, Shares::default()), "Minecraft 1.8.9", "");
        let waiting = Scene { context: GameContext::Pregame, in_match: false, ..a_match() };
        is(lines(&waiting, ALL), "Hypixel \u{b7} Bed Wars", "Waiting for the match");
        let lobby = Scene { context: GameContext::Lobby, title: b"HYPIXEL", in_match: false, ..a_match() };
        is(lines(&lobby, ALL), "Hypixel", "In a lobby");
        let film = Scene { replay: true, hypixel: false, address: b"localhost:25589", in_match: false, ..a_match() };
        is(lines(&film, ALL), "Minecraft 1.8.9", "Watching a replay");
        let joining = Scene { context: GameContext::Unknown, title: b"", in_match: false, ..a_match() };
        is(lines(&joining, ALL), "Hypixel", "Minecraft 1.8.9");
        let island = Scene { context: GameContext::Unknown, title: b"SKYBLOCK CO-OP", in_match: false, ..a_match() };
        is(lines(&island, ALL), "Hypixel \u{b7} SkyBlock", "Minecraft 1.8.9");
    }

    /// What nobody else has to know: the address and the sidebar of a server that is not known to everybody.
    #[test]
    fn a_private_place_is_not_named() {
        for address in [&b"10.0.0.7:25565"[..], b"smp.friends.example", b"nothypixel.net"] {
            let there = Scene { hypixel: false, address, title: b"QUILL'S SMP", in_match: false, ..a_match() };
            is(lines(&there, ALL), "Minecraft 1.8.9", "On a server");
        }
        let odd = Scene { title: b"QUILL'S HOUSE", ..a_match() };
        assert_eq!(lines(&odd, ALL).0, "Hypixel");
        let club = Scene { hypixel: false, address: b"eu.mcpvp.club", in_match: false, ..a_match() };
        is(lines(&club, ALL), "Minecraft 1.8.9", "PvP Club");
        let alone = Scene { minecraft: "26.4.1", in_world: true, ..Scene::default() };
        is(lines(&alone, ALL), "Minecraft 26.4.1", "Singleplayer");
        is(lines(&Scene { in_world: false, ..alone }, ALL), "Minecraft 26.4.1", "In the menus");
    }

    #[test]
    fn it_counts_each_player_once_a_match() {
        let mut p = Presence::default();
        p.flag(1, b"a");
        p.flag(1, b"a");
        p.flag(1, b"b");
        assert_eq!(p.flagged(1), 2);
        assert_eq!(p.flagged(2), 0);
        p.flag(3, b"a");
        assert_eq!(p.flagged(3), 1);
    }

    #[test]
    fn the_time_does_not_waver() {
        let mut p = Presence::default();
        assert_eq!(p.since(None, 60_000.0, 1000), 940);
        assert_eq!(p.since(None, 61_999.0, 1001), 940);
        assert_eq!(p.since(Some(1), 500.0, 1100), 1100);
        assert_eq!(p.since(Some(1), 9_500.0, 1110), 1100);
        assert!(p.due(1000.0) && !p.due(1999.0) && p.due(2000.0));
        assert!(!p.is_in_world(0.0));
        p.in_world(1000.0);
        assert!(p.is_in_world(3999.0) && !p.is_in_world(4000.0));
    }
}
