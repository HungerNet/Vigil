//! What the runtime's chat features share: the briefing's line, the highlight's style and the name lookups. The tiers, their shapes
//! and who is in the briefing are `vigil_app::language`, as in the menu.

use super::alerts::chat_prefix;
use crate::host::{RuntimePlayer, RuntimeState};
use vigil_app::language::{self, Briefing, Candidate, GLYPH_CONFIRMED, GLYPH_NICKED, GLYPH_WATCHING};
pub use vigil_app::language::{NickInfo, Tier, tier_glyph, tier_of};

/// A player's nick state by key (None: unknown).
pub type NickLookup<'a> = dyn Fn(&[u8]) -> Option<NickInfo> + 'a;

/// The briefing about the engine's players. `nicks` answers a player's nick state (None: unknown).
pub fn build_briefing(players: &[RuntimePlayer], nicks: Option<&NickLookup<'_>>) -> Briefing {
    language::briefing(players.iter().filter(|r| !r.local && r.in_this_game && r.participant).map(|r| Candidate {
        key: &r.key,
        name: &r.name,
        suspicion: r.suspicion,
        peak_suspicion: r.peak_suspicion,
        prior_detections: r.prior_detections,
        scenes_seen: r.scenes_seen,
        watched: r.watched,
        confirmed: r.confirmed,
        exempt: r.exempt,
        first_reason: &r.first_reason,
        nick: nicks.and_then(|f| f(&r.key)).unwrap_or_default(),
    }))
}

/// The briefing as a chat line, or empty.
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

/// The briefing is due 3 s after each match starts.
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

/// How a player is highlighted.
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

/// How to draw entity `entity_id`, if at all. `colors` gives (severity, verdict) for a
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

/// The first present player the highlight would show.
pub fn highlight_trigger(players: &[RuntimePlayer], threshold: f32, confirmed_too: bool) -> Option<&RuntimePlayer> {
    players.iter().find(|r| r.present && !r.local && (r.suspicion >= threshold || (confirmed_too && r.confirmed)))
}

/// The key of the player with this (lower-case) name, or empty.
pub fn resolve_player(players: &[RuntimePlayer], lower_name: &[u8]) -> Vec<u8> {
    players.iter().find(|r| r.name.to_ascii_lowercase() == lower_name).map(|r| r.key.clone()).unwrap_or_default()
}
