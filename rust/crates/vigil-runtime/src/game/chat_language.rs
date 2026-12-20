//! `src/game/chat_language.{h,cpp}`: the tiers, the match briefing, the highlight's style and the name
//! lookups the runtime's chat features share.

use super::alerts::chat_prefix;
use crate::host::{RuntimePlayer, RuntimeState};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tier {
    Clear,
    Low,
    Elevated,
    High,
    Critical,
}

/// `tierOf`: 15 / 40 / 65 / 85.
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

/// `tierGlyph`: none below Elevated; ◇ Elevated, ◆ High, ⚠ Critical.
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayerMarks {
    pub watched: bool,
    pub confirmed: bool,
    pub exempt: bool,
    pub nicked: bool,
}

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

/// `NickLookup`: a player's nick state by key (None: unknown).
pub type NickLookup<'a> = dyn Fn(&[u8]) -> Option<NickInfo> + 'a;

fn cat(parts: &[&[u8]]) -> Vec<u8> {
    parts.concat()
}

/// `buildBriefing`: who in this game deserves a mention. `nicks` answers a player's nick state (None: unknown).
pub fn build_briefing(players: &[RuntimePlayer], nicks: Option<&NickLookup<'_>>) -> Briefing {
    let mut b = Briefing::default();
    for r in players {
        if r.local || !r.in_this_game || !r.participant {
            continue;
        }
        b.players += 1;
        let nick = nicks.and_then(|f| f(&r.key));
        let mut be = BriefingEntry {
            key: r.key.clone(),
            name: r.name.clone(),
            suspicion: r.suspicion,
            marks: PlayerMarks {
                watched: r.watched,
                confirmed: r.confirmed,
                exempt: r.exempt,
                nicked: nick.as_ref().is_some_and(|n| n.nicked),
            },
            ..BriefingEntry::default()
        };
        let nick = nick.unwrap_or_default();
        if be.marks.exempt {
            continue; // the user decided this player isn't worth judging
        }
        if be.marks.confirmed {
            be.priority = 0;
            be.reason = b"Confirmed by you".to_vec();
            if !r.first_reason.is_empty() {
                be.reason = cat(&[&be.reason, " \u{B7} ".as_bytes(), &r.first_reason]);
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
    // std::stable_sort with (priority, then higher suspicion): sort_by is stable.
    b.entries.sort_by(|a, c| {
        if a.priority != c.priority {
            a.priority.cmp(&c.priority)
        } else if a.suspicion > c.suspicion {
            std::cmp::Ordering::Less
        } else if c.suspicion > a.suspicion {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    });
    b
}

/// `briefingLine`: the chat line, or empty.
pub fn briefing_line(b: &Briefing) -> Vec<u8> {
    if b.entries.is_empty() {
        return Vec::new();
    }
    let mut line = chat_prefix();
    line.extend_from_slice(format!("\u{A7}7Match briefing \u{B7} {} players:", b.players).as_bytes());
    let shown = b.entries.len().min(4);
    for (i, e) in b.entries.iter().take(shown).enumerate() {
        let shape = if e.marks.confirmed {
            format!("\u{A7}d{GLYPH_CONFIRMED}")
        } else if e.marks.watched {
            format!("\u{A7}b{GLYPH_WATCHING}")
        } else if e.marks.nicked && e.priority == 4 {
            format!("\u{A7}5{GLYPH_NICKED}")
        } else {
            format!("\u{A7}e{}", tier_glyph(Tier::High))
        };
        line.extend_from_slice(if i > 0 { " \u{A7}8\u{B7} ".as_bytes() } else { b" " });
        line.extend_from_slice(shape.as_bytes());
        line.extend_from_slice(" \u{A7}f".as_bytes());
        line.extend_from_slice(&e.name);
        line.extend_from_slice(" \u{A7}8(".as_bytes());
        line.extend_from_slice(&e.reason);
        line.push(b')');
    }
    if b.entries.len() > shown {
        line.extend_from_slice(format!(" \u{A7}7+{}", b.entries.len() - shown).as_bytes());
    }
    line
}

/// `BriefingClock`: the briefing is due 3 s after each match starts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BriefingClock {
    pub briefed_match: u64,
    pub due_ms: f64,
}

impl Default for BriefingClock {
    fn default() -> Self {
        BriefingClock { briefed_match: 0, due_ms: -1.0 }
    }
}

impl BriefingClock {
    pub fn due(&mut self, s: &RuntimeState) -> bool {
        if s.match_count != self.briefed_match {
            self.briefed_match = s.match_count;
            self.due_ms = s.match_started_ms + 3000.0;
        }
        if self.due_ms <= 0.0 || s.last_time_ms < self.due_ms {
            return false;
        }
        self.due_ms = -1.0;
        s.in_match
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HighlightSettings {
    pub threshold: f32,
    pub fill: bool,
    pub confirmed_too: bool,
    pub markers: bool,
}

impl Default for HighlightSettings {
    fn default() -> Self {
        HighlightSettings { threshold: 50.0, fill: true, confirmed_too: true, markers: true }
    }
}

/// `HighlightStyle` (src/game/highlight.h).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HighlightStyle {
    /// Outline colour (0xRRGGBB).
    pub rgb: i32,
    /// Marker ring: Vigil's confidence colour.
    pub ring_rgb: i32,
    /// Tinted volume (0 = none).
    pub fill_alpha: f32,
    pub marker: bool,
    /// 0 none, 1 elevated, 2 high, 3 critical.
    pub tier: i32,
    /// 0..100.
    pub confidence: f32,
    pub confirmed: bool,
    pub verdict_rgb: i32,
}

/// `highlightStyle`: how to draw entity `entity_id`, if at all. `colors` gives (severity, verdict) for a
/// confidence.
pub fn highlight_style(
    players: &[RuntimePlayer],
    entity_id: i32,
    hs: &HighlightSettings,
    colors: &dyn Fn(f32) -> (i32, i32),
) -> Option<HighlightStyle> {
    let threshold = hs.threshold;
    for r in players {
        if r.entity_id != entity_id || !r.present || r.local {
            continue;
        }
        if r.exempt {
            return None; // exempt players are never highlighted
        }
        let confirmed = hs.confirmed_too && r.confirmed;
        if r.suspicion < threshold && !confirmed {
            return None;
        }
        let tier = tier_of(r.suspicion);
        let (severity_rgb, verdict_rgb) = colors(r.suspicion);
        let k = ((r.suspicion - threshold) / 1.0f32.max(100.0 - threshold)).clamp(0.0, 1.0);
        return Some(HighlightStyle {
            rgb: if confirmed { verdict_rgb } else { severity_rgb },
            ring_rgb: severity_rgb,
            fill_alpha: if hs.fill { 0.06 + 0.08 * k } else { 0.0 },
            marker: hs.markers,
            tier: match tier {
                Tier::Critical => 3,
                Tier::High => 2,
                Tier::Elevated => 1,
                _ => 0,
            },
            confidence: r.suspicion,
            confirmed,
            verdict_rgb,
        });
    }
    None
}

/// `highlightTrigger`: the first present player the highlight would show.
pub fn highlight_trigger(players: &[RuntimePlayer], threshold: f32, confirmed_too: bool) -> Option<&RuntimePlayer> {
    players.iter().find(|r| r.present && !r.local && (r.suspicion >= threshold || (confirmed_too && r.confirmed)))
}

/// `resolvePlayer`: the key of the player with this (lower-case) name, or empty.
pub fn resolve_player(players: &[RuntimePlayer], lower_name: &[u8]) -> Vec<u8> {
    players.iter().find(|r| r.name.to_ascii_lowercase() == lower_name).map(|r| r.key.clone()).unwrap_or_default()
}
