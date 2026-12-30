//! The suspicion language (its words and shapes: `language.rs`, shared with the game's chat): one representation of "how suspicious is this
//! player" (Vigil's confidence: the halo) and "what have I concluded about them" (the user's verdict: a badge in the theme's
//! verdict color), shared by every surface.

use vigil_detection::check::CheckCategory;
use vigil_detection::engine::Engine;
use vigil_detection::session::PlayerRecord;
use vigil_ui::anim::motion;
use vigil_ui::cpp::{clampf, maxf, minf};
use vigil_ui::draw::Texture;
use vigil_ui::font::{Align, TextStyle, type_ as ty};
use vigil_ui::gfx::{Color, Rect};
use vigil_ui::icons::{Icon, draw_icon};
use vigil_ui::theme::Theme;
use vigil_ui::widgets::{Id, Ui, format_number, hash_id_seed};

use crate::host::{self, Host};
use crate::language::{self, Candidate, NickInfo};
pub use crate::language::{Briefing, BriefingEntry, PlayerMarks, Tier, tier_of};
use crate::state::{lh, s, tw, txt, txta};

pub fn tier_name(t: Tier) -> &'static str {
    match t {
        Tier::Low => "Low",
        Tier::Elevated => "Elevated",
        Tier::High => "High",
        Tier::Critical => "Critical",
        Tier::Clear => "No concern",
    }
}

pub fn tier_color(t: &Theme, tier: Tier) -> Color {
    match tier {
        Tier::Low => t.severity(30.0),
        Tier::Elevated => t.severity(55.0),
        Tier::High => t.severity(76.0),
        Tier::Critical => t.severity(96.0),
        Tier::Clear => t.text_faint,
    }
}

pub fn marks_of(e: &Engine, h: &mut dyn Host, key: &[u8]) -> PlayerMarks {
    PlayerMarks {
        watched: e.marks().watched(key),
        confirmed: e.marks().confirmed(key),
        exempt: e.marks().exempt(key),
        nicked: host::identity_find(h, key).is_some_and(|p| p.nicked),
    }
}

pub fn category_concern(c: CheckCategory) -> &'static str {
    match c {
        CheckCategory::Combat => "Unusual combat",
        CheckCategory::Movement => "Unusual movement",
        _ => "Unusual building",
    }
}

/// What to say about a player in one short phrase on a summary surface: a check name (Elevated and up),
/// a category phrase (Low), or empty (nothing observed). Pure (`ui_logic`: *uncertain finding language*).
pub fn concern_label(e: &Engine, r: &PlayerRecord) -> String {
    let top = r.top_check();
    if top < 0 || top as usize >= e.checks().len() {
        return String::new();
    }
    let c = &e.checks()[top as usize];
    let top_value = r.checks[top as usize].model.value();
    if tier_of(vigil_ui::cpp::maxf(r.suspicion, top_value)) >= Tier::Elevated {
        return c.base.name.to_string();
    }
    category_concern(c.base.category).to_string()
}

#[derive(Clone, Copy, Debug)]
pub struct HaloStyle {
    pub confidence: f32,
    pub marks: PlayerMarks,
    pub present: bool,
    pub pulse_at: f64,
    pub badge: bool,
    pub cutout: Color,
}

impl Default for HaloStyle {
    fn default() -> Self {
        HaloStyle {
            confidence: 0.0,
            marks: PlayerMarks::default(),
            present: true,
            pulse_at: -10.0,
            badge: true,
            cutout: Color::new(0.0, 0.0, 0.0, 0.0),
        }
    }
}

/// Circular face inside the confidence halo. `rc` is the square holding the whole component.
pub fn player_halo(ui: &mut Ui, h: &mut dyn Host, id: Id, key: &[u8], name: &[u8], rc: Rect, st: &HaloStyle) {
    let t = ui.th();
    let size = minf(rc.w, rc.h);
    let (cx, cy) = (rc.cx(), rc.cy());
    let v = ui.anim(id, st.confidence, motion::VALUE);
    let tier = tier_of(v);
    const WEIGHT: [f32; 5] = [0.0, 0.050, 0.066, 0.082, 0.10];
    let track_w = maxf(1.0, size * 0.035);
    let arc_w = if tier == Tier::Clear { track_w } else { clampf(size * WEIGHT[tier as usize], 1.6, 5.0) };
    let ring_r = size * 0.5 - arc_w * 0.5 - 0.75;
    let face_r = ring_r - arc_w * 0.5 - maxf(1.5, size * 0.055);
    let alpha = if st.present { 1.0 } else { 0.5 };
    let sev = t.severity(v);

    if tier >= Tier::High && t.glow > 0.0 {
        let g = (if tier == Tier::Critical { 0.32 } else { 0.2 }) * maxf(0.35, t.glow) * alpha;
        ui.r.shadow(
            Rect::new(cx - ring_r, cy - ring_r, ring_r * 2.0, ring_r * 2.0),
            ring_r,
            size * 0.22,
            sev.with_alpha(g),
            0.0,
            0.0,
        );
    }
    let p = motion::pulse(ui.time, st.pulse_at);
    if p > 0.01 {
        ui.r.ring(cx, cy, ring_r + arc_w * 0.5 + 1.5 + size * 0.12 * p, 1.5, sev.with_alpha(0.55 * p));
    }

    // Face.
    let face = host::player_face(h, key).filter(|f| f.texture != 0);
    ui.r.circle(cx, cy, face_r, if t.light { Color::rgb(0xE4E8EF) } else { t.inset.lighter(0.05) });
    if let Some(f) = face {
        let tint = Color::new(1.0, 1.0, 1.0, alpha);
        ui.r.image_disc(Texture::Host(f.texture), cx, cy, face_r, f.u0, f.v0, f.u1, f.v1, tint);
        ui.r.image_disc(Texture::Host(f.texture), cx, cy, face_r, f.hu0, f.hv0, f.hu1, f.hv1, tint);
    } else {
        let ini: Vec<u8> = if name.is_empty() { b"?".to_vec() } else { vec![name[0].to_ascii_uppercase()] };
        let stl: TextStyle = if face_r * 2.0 >= 40.0 {
            ty::TITLE
        } else if face_r * 2.0 >= 24.0 {
            ty::BODY_STRONG
        } else {
            ty::CAPTION
        };
        let l = lh(ui, stl);
        txta(ui, stl, cx, cy - l * 0.5, &s(&ini), t.text_muted.alpha(alpha), Align::Center, 0.0);
    }
    ui.r.ring(
        cx,
        cy,
        face_r,
        maxf(1.0, size * 0.025),
        (if t.light { Color::new(0.0, 0.0, 0.0, 0.12) } else { Color::new(0.0, 0.0, 0.0, 0.35) }).alpha(alpha),
    );

    // Track and confidence arc (12 o'clock, clockwise).
    ui.r.ring(
        cx,
        cy,
        ring_r,
        track_w,
        (if t.light { Color::new(0.0, 0.0, 0.0, 0.09) } else { Color::new(1.0, 1.0, 1.0, 0.09) }).alpha(alpha),
    );
    if v >= 1.0 {
        ui.r.arc(cx, cy, ring_r, arc_w, 0.0, 6.2831853 * clampf(v / 100.0, 0.0, 1.0), sev.alpha(alpha), true);
    }

    if st.badge && (st.marks.confirmed || st.marks.watched || st.marks.exempt) {
        let br = maxf(5.0, size * 0.17);
        let (bx, by) = (cx + ring_r * 0.7071, cy + ring_r * 0.7071);
        let cut = if st.cutout.a > 0.0 { st.cutout } else { t.surface };
        ui.r.circle(bx, by, br + maxf(1.5, size * 0.035), cut);
        if st.marks.confirmed {
            ui.r.circle(bx, by, br, t.verdict);
            draw_icon(&mut ui.r, Icon::ShieldCheck, bx - br * 0.72, by - br * 0.72, br * 1.44, t.text_on_accent, 1.8);
        } else if st.marks.exempt {
            ui.r.circle(bx, by, br, t.text_muted);
            draw_icon(&mut ui.r, Icon::Exempt, bx - br * 0.72, by - br * 0.72, br * 1.44, cut, 2.0);
        } else {
            ui.r.circle(bx, by, br, t.accent);
            ui.r.ring(bx, by, br * 0.42, maxf(1.2, br * 0.22), t.text_on_accent);
        }
    }
}

pub fn suspicion_label_width(ui: &mut Ui, c: f32, percent: bool) -> f32 {
    let tier = tier_of(c);
    let mut w = tw(ui, ty::SMALL_STRONG, tier_name(tier));
    if percent && tier != Tier::Clear {
        w += tw(ui, ty::NUMERIC, &format!(" {}%", format_number(f64::from(c), 0)));
    }
    w
}

/// "High · 78%" — the tier word in its color, the number secondary and tabular. Returns the width.
pub fn suspicion_label(ui: &mut Ui, x: f32, y: f32, c: f32, align: Align, percent: bool) -> f32 {
    let t = ui.th();
    let tier = tier_of(c);
    let w = suspicion_label_width(ui, c, percent);
    let mut px = match align {
        Align::Right => x - w,
        Align::Center => x - w * 0.5,
        Align::Left => x,
    };
    px += txt(
        ui,
        ty::SMALL_STRONG,
        px,
        y,
        tier_name(tier),
        if tier == Tier::Clear { t.text_faint } else { tier_color(&t, tier) },
    );
    if percent && tier != Tier::Clear {
        txt(ui, ty::NUMERIC, px, y, &format!(" {}%", format_number(f64::from(c), 0)), t.text_muted);
    }
    w
}

pub fn mark_chip_width(ui: &mut Ui, m: &PlayerMarks) -> f32 {
    if m.confirmed {
        return tw(ui, ty::CAPTION, "Confirmed by you") + 34.0;
    }
    if m.exempt {
        return tw(ui, ty::CAPTION, "Exempt") + 32.0;
    }
    if m.watched {
        return tw(ui, ty::CAPTION, "Watching") + 32.0;
    }
    0.0
}

/// Capsule for the user's marks. Returns the width (0 = nothing).
pub fn mark_chip(ui: &mut Ui, x: f32, y: f32, m: &PlayerMarks) -> f32 {
    let t = ui.th();
    let w = mark_chip_width(ui, m);
    if w <= 0.0 {
        return 0.0;
    }
    let rc = Rect::new(x, y, w, 20.0);
    let c = if m.confirmed {
        t.verdict
    } else if m.exempt {
        t.text_muted
    } else {
        t.accent
    };
    ui.r.round_rect(rc, 10.0, c.with_alpha(if t.light { 0.14 } else { 0.16 }));
    ui.r.round_rect_stroke(rc, 10.0, 1.0, c.with_alpha(0.45));
    let tc = if t.light { c.darker(0.2) } else { c.lighter(0.15) };
    if m.confirmed {
        draw_icon(&mut ui.r, Icon::ShieldCheck, rc.x + 7.0, rc.y + 3.0, 14.0, tc, 1.6);
    } else if m.exempt {
        draw_icon(&mut ui.r, Icon::Exempt, rc.x + 6.0, rc.y + 3.0, 14.0, tc, 1.6);
    } else {
        ui.r.ring(rc.x + 13.0, rc.cy(), 4.2, 1.6, tc);
        ui.r.circle(rc.x + 13.0, rc.cy(), 1.4, tc);
    }
    let l = lh(ui, ty::CAPTION);
    txt(
        ui,
        ty::CAPTION,
        rc.x + 25.0,
        rc.cy() - l * 0.5,
        if m.confirmed {
            "Confirmed by you"
        } else if m.exempt {
            "Exempt"
        } else {
            "Watching"
        },
        tc,
    );
    if m.exempt {
        // hashId("exempt-chip-tip", static_cast<Id>(x * 7.f + y)): float → uint64 truncation.
        let seed = vigil_ui::cpp::trunc_u64(x * 7.0 + y);
        ui.tooltip(
            hash_id_seed("exempt-chip-tip", seed),
            &rc,
            "Exempt by you: listed, but Vigil never judges this player (no evidence, alerts, or highlight)."
                .to_string(),
        );
    }
    w
}

// ── Match briefing ────────────────────────────────────────────────────────────────────────────

/// Who in the current game is worth knowing about.
pub fn build_briefing(e: &Engine, h: &mut dyn Host) -> Briefing {
    language::briefing(e.session().players().iter().filter(|r| !r.local && e.in_this_game(r) && r.participant).map(
        |r| {
            let (m, nick) = (marks_of(e, h, &r.key), host::identity_find(h, &r.key).unwrap_or_default());
            Candidate {
                key: &r.key,
                name: &r.name,
                suspicion: r.suspicion,
                peak_suspicion: r.peak_suspicion,
                prior_detections: r.prior_detections,
                scenes_seen: r.scenes_seen,
                watched: m.watched,
                confirmed: m.confirmed,
                exempt: m.exempt,
                first_reason: e.marks().find(&r.key).and_then(|m| m.reasons.first()).map_or(b"", |t| t),
                nick: NickInfo {
                    nicked: m.nicked,
                    real_name: nick.real_name.into_bytes(),
                    candidates: nick.candidates.into_iter().map(String::into_bytes).collect(),
                },
            }
        },
    ))
}

/// The suspicion label's text without drawing (tests).
pub fn suspicion_text(c: f32) -> String {
    let tier = tier_of(c);
    if tier == Tier::Clear {
        return tier_name(tier).to_string();
    }
    format!("{} {}%", tier_name(tier), format_number(f64::from(c), 0))
}
