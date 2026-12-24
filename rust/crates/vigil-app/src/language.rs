//! The words and shapes for "how suspicious is this player", shared by the menu and the overlay (`suspicion.rs`) and by the game's
//! chat and highlight (vigil-runtime's `game/chat_language.rs`), so that they never say different things: the tiers, their
//! shapes, the user's marks, and the match briefing.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tier {
    #[default]
    Clear = 0,
    Low = 1,
    Elevated = 2,
    High = 3,
    Critical = 4,
}

/// The tier of a confidence: they begin at 15, 40, 65 and 85.
pub fn tier_of(c: f32) -> Tier {
    if c < 15.0 {
        Tier::Clear
    } else if c < 40.0 {
        Tier::Low
    } else if c < 65.0 {
        Tier::Elevated
    } else if c < 85.0 {
        Tier::High
    } else {
        Tier::Critical
    }
}

/// The tier as a shape, for the chat, where Vigil cannot draw: none below Elevated; ◇ Elevated, ◆ High, ⚠ Critical.
pub fn tier_glyph(t: Tier) -> &'static str {
    match t {
        Tier::Elevated => "\u{25C7}",
        Tier::High => "\u{25C6}",
        Tier::Critical => "\u{26A0}",
        _ => "",
    }
}

pub const GLYPH_WATCHING: &str = "\u{25CE}";
pub const GLYPH_CONFIRMED: &str = "\u{2716}";
pub const GLYPH_NICKED: &str = "\u{2248}";

/// What the user has concluded about a player, and whether they are nicked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayerMarks {
    pub watched: bool,
    pub confirmed: bool,
    pub exempt: bool,
    pub nicked: bool,
}

/// What the identity tools know about a player.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NickInfo {
    pub nicked: bool,
    pub real_name: Vec<u8>,
    pub candidates: Vec<Vec<u8>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BriefingEntry {
    pub key: Vec<u8>,
    pub name: Vec<u8>,
    pub suspicion: f32,
    pub marks: PlayerMarks,
    /// Why they are listed ("Confirmed by you · KillAura").
    pub reason: Vec<u8>,
    /// Lower first.
    pub priority: i32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Briefing {
    /// Players in this game.
    pub players: i32,
    pub entries: Vec<BriefingEntry>,
}

fn cat(parts: &[&[u8]]) -> Vec<u8> {
    parts.concat()
}

/// A player of this game, as far as the briefing asks about them.
#[derive(Clone, Debug, Default)]
pub struct Candidate<'a> {
    pub key: &'a [u8],
    pub name: &'a [u8],
    pub suspicion: f32,
    pub peak_suspicion: f32,
    pub prior_detections: i32,
    pub scenes_seen: i32,
    pub watched: bool,
    pub confirmed: bool,
    pub exempt: bool,
    /// The first reason the user gave when they confirmed the player.
    pub first_reason: &'a [u8],
    pub nick: NickInfo,
}

/// Who in this game deserves a mention: for the players of this game except the user.
pub fn briefing<'a>(players: impl IntoIterator<Item = Candidate<'a>>) -> Briefing {
    let mut b = Briefing::default();
    for r in players {
        b.players += 1;
        let nick = &r.nick;
        let mut be = BriefingEntry {
            key: r.key.to_vec(),
            name: r.name.to_vec(),
            suspicion: r.suspicion,
            marks: PlayerMarks { watched: r.watched, confirmed: r.confirmed, exempt: r.exempt, nicked: nick.nicked },
            ..BriefingEntry::default()
        };
        if be.marks.exempt {
            continue; // the user decided this player isn't worth judging
        }
        if be.marks.confirmed {
            be.priority = 0;
            be.reason = b"Confirmed by you".to_vec();
            if !r.first_reason.is_empty() {
                be.reason = cat(&[&be.reason, " \u{B7} ".as_bytes(), r.first_reason]);
            }
        } else if be.marks.watched {
            be.priority = 1;
            be.reason = b"On your watchlist".to_vec();
        } else if r.prior_detections > 0 {
            be.priority = 2;
            let times = if r.prior_detections == 1 { "time" } else { "times" };
            be.reason = format!("Detected {} {times} in earlier sessions", r.prior_detections).into_bytes();
        } else if r.peak_suspicion >= 65.0 && r.scenes_seen > 1 {
            be.priority = 3;
            be.reason = b"High suspicion in an earlier game".to_vec();
        } else if be.marks.nicked {
            be.priority = 4;
            be.reason = if !nick.real_name.is_empty() {
                cat(&["Nicked \u{B7} likely ".as_bytes(), &nick.real_name])
            } else if nick.candidates.len() == 1 {
                cat(&["Nicked \u{B7} likely ".as_bytes(), &nick.candidates[0]])
            } else {
                b"Nicked".to_vec()
            };
        } else {
            continue;
        }
        b.entries.push(be);
    }
    // By priority, then the higher suspicion; equal ones keep their order.
    b.entries.sort_by(|a, c| {
        a.priority.cmp(&c.priority).then(c.suspicion.partial_cmp(&a.suspicion).unwrap_or(std::cmp::Ordering::Equal))
    });
    b
}
