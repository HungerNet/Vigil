//! The evidence card: a picture of what Vigil has on a player, to send to friends or with a report. It is drawn in memory with the
//! interface's own toolkit, in the user's theme.

use vigil_detection::clock::{Civil, to_time_t};
use vigil_detection::engine::Engine;
use vigil_detection::evidence::Evidence;
use vigil_detection::session::PlayerRecord;
use vigil_ui::font::{Align, type_ as ty};
use vigil_ui::gfx::{Color, Rect, Renderer};
use vigil_ui::icons::draw_logo;
use vigil_ui::soft::Soft;
use vigil_ui::widgets::{Ui, format_number};

use crate::pages::replay::{View, better_from_the_side, draw_scene};
use crate::plain;
use crate::records::crt_local_time;
use crate::state::{s, tw, txt, txta};
use crate::suspicion::{tier_color, tier_name, tier_of};

/// Of the picture, in the interface's units and in pixels: chat programs show it small, so everything on it is large.
const W: f32 = 640.0;
const H: f32 = 360.0;
const SCALE: f32 = 2.0;
/// The most observations on it.
const LINES: usize = 3;

/// A finished picture: rows from the top, four bytes each pixel.
#[derive(Debug)]
pub struct Picture {
    pub w: usize,
    pub h: usize,
    pub rgba: Vec<u8>,
}

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

pub fn civil(epoch_ms: f64) -> Civil {
    crt_local_time().at(to_time_t(epoch_ms / 1000.0)).unwrap_or(vigil_detection::clock::civil_utc(0))
}

/// "28 Dec 2026, 15:20".
pub fn date_text(epoch_ms: f64) -> String {
    let c = civil(epoch_ms);
    let month = MONTHS[(c.month.clamp(1, 12) - 1) as usize];
    format!("{} {month} {}, {:02}:{:02}", c.day, c.year, c.hour, c.minute)
}

/// The strongest of each kind, the strongest first; those of checks in beta only where there is nothing else.
fn strongest(p: &PlayerRecord) -> Vec<&Evidence> {
    let trial = |e: &Evidence| p.checks.get(e.check as usize).is_some_and(|c| c.on_trial);
    let mut all: Vec<&Evidence> = p.evidence.iter().collect();
    all.sort_by(|a, b| {
        let strength = |e: &Evidence| e.weight * e.severity;
        trial(a).cmp(&trial(b)).then(strength(b).total_cmp(&strength(a))).then(b.id.cmp(&a.id))
    });
    let mut kinds = Vec::new();
    all.retain(|e| {
        let new = !kinds.contains(&(e.check, e.indicator));
        kinds.push((e.check, e.indicator));
        new
    });
    let only_trial = all.first().is_some_and(|e| trial(e));
    all.retain(|e| trial(e) == only_trial);
    all.truncate(LINES);
    all
}

/// The card for a player, as of `epoch_ms`.
pub fn draw(e: &Engine, p: &PlayerRecord, version: &str, epoch_ms: f64) -> Picture {
    let soft = Soft::new((W * SCALE) as i32, (H * SCALE) as i32);
    let mut ui = Ui::new();
    ui.r = Renderer::with_backend(Box::new(soft.clone()));
    ui.fonts.initialize();
    ui.fonts.set_scale(SCALE);
    ui.cut_text = false;
    ui.r.begin((W * SCALE) as i32, (H * SCALE) as i32, SCALE, false);
    ui.begin_frame(1.0);
    contents(&mut ui, e, p, version, epoch_ms);
    ui.r.end();
    let canvas = soft.canvas();
    let (w, h) = ((W * SCALE) as usize, (H * SCALE) as usize);
    Picture { w, h, rgba: canvas.read().chunks_exact(w * 4).rev().flatten().copied().collect() }
}

fn contents(ui: &mut Ui, e: &Engine, p: &PlayerRecord, version: &str, epoch_ms: f64) {
    let t = ui.th();
    let page = Rect::new(0.0, 0.0, W, H);
    ui.r.rect(page, t.window_top.with_alpha(1.0));
    ui.r.round_rect_gradient(page, 0.0, t.window_top.with_alpha(1.0), t.window_bottom.with_alpha(1.0));
    let pad = 24.0;

    draw_logo(&mut ui.r, pad, 18.0, 24.0, t.text, t.accent);
    txt(ui, ty::WORDMARK, pad + 34.0, 21.0, "VIGIL", t.text);
    txta(ui, ty::SMALL, W - pad, 23.0, &date_text(epoch_ms), t.text_muted, Align::Right, 0.0);
    ui.r.rect(Rect::new(pad, 54.0, W - pad * 2.0, 1.0), t.divider);

    // Who, and how sure.
    let list = strongest(p);
    let checks = e.checks();
    let faded = p.peak_suspicion > p.suspicion + 5.0;
    let confidence = if faded { p.peak_suspicion } else { p.suspicion };
    let color = t.severity(confidence);
    let clip = list.iter().find_map(|ev| Some((*ev, p.clip_at(ev.tick)?)));
    let left_w = if clip.is_some() { 286.0 } else { W - pad * 2.0 };
    let (cx, cy) = (pad + 34.0, 102.0);
    ui.r.ring(
        cx,
        cy,
        31.0,
        5.0,
        if t.light { Color::new(0.0, 0.0, 0.0, 0.07) } else { Color::new(1.0, 1.0, 1.0, 0.09) },
    );
    ui.r.arc(cx, cy, 31.0, 5.0, 0.0, 6.283_185_3 * (confidence / 100.0).clamp(0.0, 1.0), color, true);
    let number = format!("{}%", format_number(f64::from(confidence), 0));
    txta(ui, ty::NUMERIC_LARGE, cx, cy - 10.0, &number, t.text, Align::Center, 0.0);
    let nx = pad + 84.0;
    let nw = left_w - 84.0;
    txta(ui, ty::HEADING, nx, 74.0, &s(&p.name), t.text, Align::Left, nw);
    let tier = tier_of(confidence);
    let mut words = tier_name(tier).to_string();
    words += if faded { " \u{b7} peak" } else { "" };
    txta(ui, ty::BODY_STRONG, nx, 106.0, &words, tier_color(&t, tier), Align::Left, nw);
    let mut names: Vec<&str> = Vec::new();
    let mut lanes: Vec<usize> =
        (0..p.checks.len()).filter(|&i| p.checks[i].evidence > 0 && !p.checks[i].on_trial).collect();
    lanes.sort_by(|&a, &b| p.checks[b].peak.total_cmp(&p.checks[a].peak));
    names.extend(lanes.iter().filter(|&&i| p.checks[i].peak >= 15.0).map(|&i| checks[i].base.name));
    txta(ui, ty::SMALL, nx, 124.0, &names.join(", "), t.text_muted, Align::Left, nw);

    // What Vigil saw.
    let mut y = 160.0;
    txt(ui, ty::OVERLINE, pad, y, "STRONGEST EVIDENCE", t.text_faint);
    y += 22.0;
    if list.is_empty() {
        txt(ui, ty::BODY, pad, y, "Nothing unusual was seen.", t.text_muted);
    }
    for ev in &list {
        let chk = &checks[ev.check as usize];
        let ind = &chk.base.indicators[ev.indicator as usize];
        let trial = p.checks[ev.check as usize].on_trial;
        ui.r.circle(pad + 4.0, y + 9.0, 3.5, t.severity(ev.confidence_after));
        let what = plain::what(chk.base.id, ind.id).unwrap_or(ind.name);
        txta(ui, ty::BODY_STRONG, pad + 16.0, y, what, t.text, Align::Left, left_w - 16.0);
        let line = format!("{}{}: {}", chk.base.name, if trial { " (beta)" } else { "" }, s(&ev.summary));
        txta(ui, ty::SMALL, pad + 16.0, y + 18.0, &line, t.text_muted, Align::Left, left_w - 16.0);
        y += 42.0;
    }

    // A moment of it.
    if let Some((ev, clip)) = clip {
        let x = pad + left_w + 22.0;
        let scene = Rect::new(x, 72.0, W - pad - x, 216.0);
        let side = better_from_the_side(checks[ev.check as usize].base.id);
        let at = clip.index_of(ev.tick).unwrap_or(0);
        // A hit is best seen as it lands.
        let hit = clip.hits.iter().filter(|h| h.by == 0 && h.at.abs_diff(at) <= 3).min_by_key(|h| h.at.abs_diff(at));
        let when = hit.map_or(at, |h| h.at) as f32;
        draw_scene(ui, clip, View::of(clip, &ev.target, side), when, scene);
        let line = if side { "The moment, seen from the side" } else { "The moment, seen from above" };
        txta(ui, ty::CAPTION, scene.cx(), scene.b() + 6.0, line, t.text_faint, Align::Center, scene.w);
    }

    ui.r.rect(Rect::new(pad, H - 40.0, W - pad * 2.0, 1.0), t.divider);
    txt(ui, ty::SMALL, pad, H - 29.0, "A program's estimate, not proof.", t.text_faint);
    let by = format!("Vigil {version}");
    let w = tw(ui, ty::SMALL, &by);
    txt(ui, ty::SMALL, W - pad - w, H - 29.0, &by, t.text_faint);
}

/// The file's name: the player's, as far as a file can have it, and the time.
pub fn file_name(name: &[u8], epoch_ms: f64) -> String {
    let c = civil(epoch_ms);
    let safe: String =
        s(name).chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-')).take(32).collect();
    let safe = if safe.is_empty() { "player" } else { safe.as_str() };
    format!("{safe}-{}-{:02}-{:02}-{:02}{:02}{:02}", c.year, c.month, c.day, c.hour, c.minute, c.second)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_name_is_a_file_name() {
        assert!(file_name(b"Kestrel", 1.7e12).starts_with("Kestrel-2023-11-1"));
        assert!(file_name("../\u{a7}c<>".as_bytes(), 1.7e12).starts_with("c-2023"));
        assert!(file_name(b"..\\..", 1.7e12).starts_with("player-2023"));
    }

    #[test]
    fn a_player_without_evidence_has_a_card() {
        let e = Engine::new();
        let p = PlayerRecord { name: b"Nobody".to_vec(), ..PlayerRecord::default() };
        let picture = draw(&e, &p, "1.0", 1.7e12);
        assert_eq!((picture.w, picture.h, picture.rgba.len()), (1280, 720, 1280 * 720 * 4));
        assert!(vigil_formats::picture::png(picture.w, picture.h, &picture.rgba).is_some());
    }
}
