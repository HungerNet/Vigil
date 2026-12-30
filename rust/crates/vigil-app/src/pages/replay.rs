//! The replay of a piece of evidence: the seconds around it from above, from the side or in 3D ([`space`]), with both players, where they looked, and each hit.
//! The engine keeps these seconds (`vigil_detection::engine::clips`); this only draws them.

pub mod space;

use vigil_detection::evidence::{Evidence, Text};
use vigil_detection::session::PlayerRecord;
use vigil_detection::types::{BoxAabb, Vec3, angle_outside_box, look_vector, wrap_degrees};
use vigil_formats::clip::{Clip, HERE, HURT, Hit, INVISIBLE, ON_GROUND, Place, SNEAKS, SWINGS};
use vigil_ui::cpp::{clampf, maxf, minf};
use vigil_ui::font::{Align, type_ as ty};
use vigil_ui::gfx::{Color, Point, Rect, pt};
use vigil_ui::icons::{Icon, draw_icon};
use vigil_ui::theme::Theme;
use vigil_ui::widgets::{
    ButtonKind, Cursor, Ui, button, button_width, card, format_number, hash_id, hash_id_seed, icon_button, segmented,
    slider, vk,
};

use crate::state::{Ctx, Page, ProfileTab, s, tw, txt, txta};

/// Ticks of one second, how long a hit stays on the picture, and how long a trail is.
const SECOND: f32 = 20.0;
const HIT_STAYS: f32 = 14.0;
const TRAIL: usize = 24;
/// The replay begins so many ticks before the evidence.
const LEAD: f32 = 30.0;
/// The least and the most that the picture shows (blocks).
const NEAREST: f32 = 9.0;
const FARTHEST: f32 = 40.0;
const SPEEDS: [f32; 3] = [1.0, 0.5, 0.25];

/// In place of a number of evidence: the latest that can be watched.
pub const LATEST: u64 = u64::MAX;

/// What the Evidence tab remembers of an open replay.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Replay {
    /// Whose evidence, and which. 0: none is open.
    pub player: Text,
    pub evidence: u64,
    /// Where it is, in ticks of the clip, and the tick that the clip begins with.
    pub at: f32,
    pub begins: Option<i64>,
    pub playing: bool,
    /// Of [`SPEEDS`].
    pub speed: i32,
    /// 0 from above, 1 from the side, 2 in 3D.
    pub side: i32,
    pub camera: space::Camera,
}

/// For these the height says more than the direction.
pub fn better_from_the_side(check: &str) -> bool {
    matches!(check, "fly" | "velocity" | "bhop" | "keepy" | "throwpot" | "automace" | "criticals")
}

fn look_of(p: &Place) -> Vec3 {
    look_vector(f64::from(p.yaw), f64::from(p.pitch))
}

fn eye_height(p: &Place) -> f32 {
    if p.is(SNEAKS) { 1.54 } else { 1.62 }
}

/// Where a player was between two ticks.
fn between(places: &[Place], at: f32) -> Option<Place> {
    let i = (at.max(0.0) as usize).min(places.len().checked_sub(1)?);
    let a = places[i];
    if !a.is(HERE) {
        return None;
    }
    let f = clampf(at - i as f32, 0.0, 1.0);
    let Some(b) = places.get(i + 1).filter(|b| b.is(HERE)) else { return Some(a) };
    let far = (0..3).map(|k| (b.at[k] - a.at[k]).abs()).fold(0.0, f32::max);
    if far > 8.0 {
        return Some(a);
    }
    Some(Place {
        at: [0, 1, 2].map(|k| a.at[k] + (b.at[k] - a.at[k]) * f),
        yaw: a.yaw + wrap_degrees(f64::from(b.yaw - a.yaw)) as f32 * f,
        pitch: a.pitch + (b.pitch - a.pitch) * f,
        flags: a.flags,
    })
}

/// The one whom the suspect fights in this clip: the evidence's target, else whom they hit the most, else who was closest.
pub fn partner(clip: &Clip, target: &[u8]) -> Option<usize> {
    let mut hits = vec![0usize; clip.actors.len()];
    for h in &clip.hits {
        if h.by == 0 && h.on < hits.len() {
            hits[h.on] += 1;
        }
    }
    let most = (1..hits.len()).rev().max_by_key(|&i| hits[i]).filter(|&i| hits[i] > 0);
    let named = || (1..clip.actors.len()).find(|&i| !target.is_empty() && clip.actors[i].name == target);
    let closest = || {
        let mut best = (12.0f32, None);
        for i in 1..clip.actors.len() {
            for (a, b) in clip.actors[0].places.iter().zip(&clip.actors[i].places) {
                if a.is(HERE) && b.is(HERE) {
                    let d = (a.at[0] - b.at[0]).hypot(a.at[2] - b.at[2]);
                    if d < best.0 {
                        best = (d, Some(i));
                    }
                }
            }
        }
        best.1
    };
    named().or(most).or_else(closest)
}

/// How the clip is looked at.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub side: bool,
    pub partner: Option<usize>,
    /// How many blocks the smaller side of the picture shows.
    blocks: f32,
    /// From the side: which way of the ground goes to the right.
    along: [f32; 2],
}

impl View {
    pub fn of(clip: &Clip, target: &[u8], side: bool) -> View {
        let partner = partner(clip, target);
        let mut farthest = 0.0f32;
        let mut points: Vec<[f32; 2]> = Vec::new();
        for (i, p) in clip.actors.first().map_or(&[][..], |a| &a.places).iter().enumerate() {
            if !p.is(HERE) {
                continue;
            }
            points.push([p.at[0], p.at[2]]);
            let Some(q) = partner.and_then(|n| clip.actors[n].places.get(i)).filter(|q| q.is(HERE)) else { continue };
            points.push([q.at[0], q.at[2]]);
            let apart = (p.at[0] - q.at[0]).hypot(p.at[2] - q.at[2]).max((p.at[1] - q.at[1]).abs());
            if apart < FARTHEST * 0.6 {
                farthest = farthest.max(apart);
            }
        }
        View { side, partner, blocks: clampf(farthest * 1.6 + 3.0, NEAREST, FARTHEST), along: main_direction(&points) }
    }

    /// The middle of the picture: between the two, and calm.
    fn middle(&self, clip: &Clip, at: f32) -> [f32; 3] {
        let suspect = &clip.actors[0].places;
        let mut sum = [0.0f32; 3];
        let mut n = 0.0;
        for step in -8..=8 {
            let when = at + step as f32;
            if when < 0.0 || when > clip.len() as f32 - 1.0 {
                continue;
            }
            let Some(p) = between(suspect, when) else { continue };
            let other = self.partner.and_then(|i| between(&clip.actors[i].places, when));
            let near = other.filter(|q| {
                (p.at[0] - q.at[0]).hypot(p.at[2] - q.at[2]) < self.blocks && (p.at[1] - q.at[1]).abs() < self.blocks
            });
            for k in 0..3 {
                sum[k] += near.map_or(p.at[k], |q| (p.at[k] + q.at[k]) * 0.5);
            }
            n += 1.0;
        }
        if n > 0.0 { sum.map(|x| x / n) } else { suspect.iter().find(|p| p.is(HERE)).map_or(sum, |p| p.at) }
    }
}

/// The direction in which these points spread the most.
fn main_direction(points: &[[f32; 2]]) -> [f32; 2] {
    let n = points.len().max(1) as f32;
    let mean = [0, 1].map(|k| points.iter().map(|p| p[k]).sum::<f32>() / n);
    let (mut xx, mut zz, mut xz) = (0.0f32, 0.0f32, 0.0f32);
    for p in points {
        let (x, z) = (p[0] - mean[0], p[1] - mean[1]);
        xx += x * x;
        zz += z * z;
        xz += x * z;
    }
    let angle = 0.5 * (2.0 * xz).atan2(xx - zz);
    [angle.cos(), angle.sin()]
}

/// Blocks to places on the screen.
struct Eyes {
    view: View,
    middle: [f32; 3],
    rc: Rect,
    /// Of one block.
    px: f32,
}

impl Eyes {
    fn new(clip: &Clip, view: View, at: f32, rc: Rect) -> Eyes {
        let mut middle = view.middle(clip, at);
        if view.side {
            middle[1] += 1.0;
        }
        Eyes { view, middle, rc, px: minf(rc.w, rc.h) / view.blocks }
    }

    fn see(&self, at: [f32; 3]) -> Point {
        let d = [0, 1, 2].map(|k| at[k] - self.middle[k]);
        let (x, y) =
            if self.view.side { (d[0] * self.view.along[0] + d[2] * self.view.along[1], -d[1]) } else { (d[0], d[2]) };
        pt(self.rc.cx() + x * self.px, self.rc.cy() + y * self.px)
    }

    fn shows(&self, p: Point, margin: f32) -> bool {
        self.rc.inset(-margin).contains(p.x, p.y)
    }
}

/// Lines of one block each; every fifth is stronger.
fn grid(ui: &mut Ui, clip: &Clip, eyes: &Eyes, t: &Theme) {
    let rc = eyes.rc;
    let line = |x: f32| if (x.round() as i64).rem_euclid(5) == 0 { 0.9 } else { 0.4 };
    let half = [rc.w * 0.5 / eyes.px, rc.h * 0.5 / eyes.px];
    // From the clip's origin, so that the lines lie on the world's blocks.
    let origin = clip.origin.map(|o| (o - o.floor()) as f32);
    let (a, b) = if eyes.view.side {
        (eyes.middle[0] * eyes.view.along[0] + eyes.middle[2] * eyes.view.along[1], eyes.middle[1] + origin[1])
    } else {
        (eyes.middle[0] + origin[0], eyes.middle[2] + origin[2])
    };
    for (across, middle, half) in [(false, a, half[0]), (true, b, half[1])] {
        let up = across && eyes.view.side;
        let mut n = (middle - half).ceil();
        while n <= middle + half {
            let off = (n - middle) * eyes.px * if up { -1.0 } else { 1.0 };
            let c = t.border.alpha(line(n));
            if across {
                ui.r.rect(Rect::new(rc.x, rc.cy() + off, rc.w, 1.0), c);
            } else {
                ui.r.rect(Rect::new(rc.cx() + off, rc.y, 1.0, rc.h), c);
            }
            n += 1.0;
        }
    }
}

/// From the side: the ground wherever somebody stood on it.
fn ground(ui: &mut Ui, clip: &Clip, eyes: &Eyes, t: &Theme) {
    let mut seen: Vec<(i32, i32)> = Vec::new();
    for a in &clip.actors {
        for p in a.places.iter().filter(|p| p.is(HERE) && p.is(ON_GROUND)) {
            let at = eyes.see(p.at);
            let cell = ((at.x / eyes.px).floor() as i32, (at.y * 2.0).round() as i32);
            if eyes.shows(at, eyes.px) && !seen.contains(&cell) {
                seen.push(cell);
                let rc = Rect::new(at.x - eyes.px * 0.75, at.y, eyes.px * 1.5, 3.0);
                ui.r.rect(rc, t.text_faint.alpha(0.45));
            }
        }
    }
}

fn color_of(i: usize, partner: Option<usize>, t: &Theme) -> Color {
    if i == 0 {
        t.sev_alert
    } else if Some(i) == partner {
        t.accent
    } else {
        t.text_muted
    }
}

fn trail(ui: &mut Ui, places: &[Place], at: f32, eyes: &Eyes, c: Color) {
    let last = (at.max(0.0) as usize).min(places.len().saturating_sub(1));
    let from = last.saturating_sub(TRAIL);
    for i in from..last {
        let (a, b) = (places[i], places[i + 1]);
        if !a.is(HERE) || !b.is(HERE) || (0..3).any(|k| (a.at[k] - b.at[k]).abs() > 8.0) {
            continue;
        }
        let (p, q) = (eyes.see(a.at), eyes.see(b.at));
        let new = (i - from + 1) as f32 / TRAIL as f32;
        ui.r.line(p.x, p.y, q.x, q.y, 2.0, c.alpha(0.45 * new), false);
    }
}

/// The player's body, and where they look.
fn body(ui: &mut Ui, p: &Place, eyes: &Eyes, c: Color, wide: bool, t: &Theme) -> Point {
    let c = if p.is(INVISIBLE) { c.alpha(0.45) } else { c };
    let look = look_of(p);
    let eye = [p.at[0], p.at[1] + eye_height(p), p.at[2]];
    let ahead =
        |far: f32| eyes.see([eye[0] + look.x as f32 * far, eye[1] + look.y as f32 * far, eye[2] + look.z as f32 * far]);
    let from = eyes.see(eye);
    if wide && !eyes.view.side {
        // What is in front of them, out to three blocks.
        let turn = |by: f32| {
            let l = look_vector(f64::from(p.yaw + by), 0.0);
            eyes.see([eye[0] + l.x as f32 * 3.0, eye[1], eye[2] + l.z as f32 * 3.0])
        };
        let mut fan = vec![from];
        fan.extend((-4..=4).map(|i| turn(i as f32 * 7.5)));
        ui.r.polygon(&fan, c.alpha(0.10));
    }
    let to = ahead(if wide { 3.0 } else { 1.6 });
    ui.r.line(from.x, from.y, to.x, to.y, if wide { 2.0 } else { 1.5 }, c.alpha(if wide { 0.9 } else { 0.5 }), true);
    let hurt = p.is(HURT);
    if eyes.view.side {
        let tall = if p.is(SNEAKS) { 1.65 } else { 1.8 };
        let foot = eyes.see(p.at);
        let (w, h) = (maxf(6.0, 0.6 * eyes.px), tall * eyes.px);
        let rc = Rect::new(foot.x - w * 0.5, foot.y - h, w, h);
        ui.r.round_rect(rc, w * 0.3, c);
        if hurt {
            ui.r.round_rect_stroke(rc.inset(-3.0), w * 0.3 + 3.0, 2.0, t.sev_critical);
        }
        return pt(foot.x, rc.y);
    }
    let radius = maxf(5.0, 0.3 * eyes.px);
    ui.r.circle(from.x, from.y, radius + 2.0, t.inset);
    ui.r.circle(from.x, from.y, radius, c);
    if hurt {
        ui.r.ring(from.x, from.y, radius + 5.0, 2.0, t.sev_critical);
    }
    if p.is(SWINGS) {
        // The arm that swings: a stroke at the right hand.
        let yaw = p.yaw.to_radians();
        let facing = std::f32::consts::PI + yaw;
        ui.r.arc(from.x, from.y, radius + 3.0, 2.5, facing + 0.25, facing + 1.35, c, true);
    }
    pt(from.x, from.y - radius)
}

/// "3.91 blocks", and how far beside the victim the attacker looked when that is much.
fn hit_label(h: &Hit) -> String {
    let mut l = format!("{} blocks", format_number(f64::from(h.reach), 2));
    if h.beside >= 15.0 {
        l += &format!(", looked {}\u{b0} away", format_number(f64::from(h.beside), 0));
    }
    l
}

fn beyond(h: &Hit) -> bool {
    h.reach > h.allowed + 0.1 || h.beside >= 45.0
}

/// The line of a hit from the eye to the nearest part of the victim.
fn hit_line(h: &Hit) -> ([f32; 3], [f32; 3]) {
    let (low, high) = ([-0.3, 0.0, -0.3], [0.3, 1.8, 0.3]);
    (h.eye, [0, 1, 2].map(|k| clampf(h.eye[k], h.feet[k] + low[k], h.feet[k] + high[k])))
}

/// A label on its own ground, so that it is read over lines. `taken` keeps labels apart.
fn tag(ui: &mut Ui, x: f32, y: f32, text: &str, c: Color, within: Rect, taken: &mut Vec<Rect>, t: &Theme) {
    let w = tw(ui, ty::CAPTION, text) + 12.0;
    let x = clampf(x - w * 0.5, within.x + 6.0, maxf(within.x + 6.0, within.r() - w - 6.0));
    let mut rc = Rect::new(x, clampf(y, within.y + 6.0, within.b() - 24.0), w, 18.0);
    for _ in 0..6 {
        let Some(other) = taken.iter().find(|o| {
            let i = o.intersect(&rc);
            i.w > 0.0 && i.h > 0.0
        }) else {
            break;
        };
        rc.y = other.b() + 2.0;
    }
    if rc.b() > within.b() {
        return;
    }
    ui.r.round_rect(rc, 5.0, t.surface_raised.alpha(0.92));
    ui.r.round_rect_stroke(rc, 5.0, 1.0, c.alpha(0.35));
    txt(ui, ty::CAPTION, rc.x + 6.0, rc.y + 2.0, text, c);
    taken.push(rc);
}

/// The clip as it was at the tick `at`, in `rc`.
pub fn draw_scene(ui: &mut Ui, clip: &Clip, view: View, at: f32, rc: Rect) {
    let t = ui.th();
    if clip.is_empty() || rc.w < 20.0 || rc.h < 20.0 {
        return;
    }
    ui.r.round_rect(rc, t.radius_control, t.inset);
    ui.r.push_clip(rc);
    let eyes = Eyes::new(clip, view, at, rc);
    grid(ui, clip, &eyes, &t);
    if view.side {
        ground(ui, clip, &eyes, &t);
    }
    let now = |h: &Hit| at - h.at as f32;
    let shown: Vec<&Hit> = clip.hits.iter().filter(|h| (0.0..HIT_STAYS).contains(&now(h))).collect();
    let mut taken: Vec<Rect> = Vec::new();

    // How far the suspect reaches.
    if let (false, Some(p)) = (view.side, between(&clip.actors[0].places, at)) {
        let reach = clip.hits.iter().filter(|h| h.by == 0).map(|h| h.allowed).fold(0.0, f32::max);
        let reach = if reach > 0.0 { reach } else { 3.0 };
        let c = eyes.see(p.at);
        ui.r.ring(c.x, c.y, (reach + 0.3) * eyes.px, 1.0, t.text_faint.alpha(0.7));
        let l = format!(
            "{} blocks",
            format_number(f64::from(reach), if (reach - reach.round()).abs() < 0.01 { 0 } else { 1 })
        );
        let y = c.y - (reach + 0.3) * eyes.px - 16.0;
        if y > rc.y + 4.0 {
            txta(ui, ty::CAPTION, c.x, y, &l, t.text_faint, Align::Center, 0.0);
        }
    }
    for (i, a) in clip.actors.iter().enumerate() {
        trail(ui, &a.places, at, &eyes, color_of(i, view.partner, &t));
    }
    for h in &shown {
        let (from, to) = hit_line(h);
        let (p, q) = (eyes.see(from), eyes.see(to));
        let left = 1.0 - now(h) / HIT_STAYS;
        let c = if beyond(h) { t.sev_critical } else { t.text };
        let c = c.alpha((0.35 + 0.65 * left) * if h.by == 0 { 1.0 } else { 0.35 });
        ui.r.line(p.x, p.y, q.x, q.y, if h.by == 0 { 2.5 } else { 1.5 }, c, true);
        ui.r.circle(q.x, q.y, 3.0 + 3.0 * left, c);
    }
    let mut heads: Vec<(usize, Point)> = Vec::new();
    // The two that matter lie on top.
    let mut order: Vec<usize> = (0..clip.actors.len()).collect();
    order.sort_by_key(|&i| if i == 0 { 2 } else { i32::from(Some(i) == view.partner) });
    for i in order {
        let Some(p) = between(&clip.actors[i].places, at) else { continue };
        if eyes.shows(eyes.see(p.at), eyes.px * 2.0) {
            heads.push((i, body(ui, &p, &eyes, color_of(i, view.partner, &t), i == 0 || Some(i) == view.partner, &t)));
        }
    }
    for (i, head) in heads.iter().rev() {
        let c = color_of(*i, view.partner, &t);
        if !rc.contains(head.x, head.y) {
            continue;
        }
        tag(ui, head.x, head.y - 26.0, &s(&clip.actors[*i].name), c, rc, &mut taken, &t);
    }
    // Only the latest hit on each says how far it was.
    let mut said: Vec<usize> = Vec::new();
    for h in shown.iter().rev().filter(|h| h.by == 0) {
        if said.contains(&h.on) {
            continue;
        }
        said.push(h.on);
        let (from, to) = hit_line(h);
        let (p, q) = (eyes.see(from), eyes.see(to));
        let c = if beyond(h) { t.sev_critical } else { t.text };
        tag(ui, (p.x + q.x) * 0.5, (p.y + q.y) * 0.5 + 10.0, &hit_label(h), c, rc, &mut taken, &t);
    }
    if !view.side {
        // North is up.
        let (x, y) = (rc.r() - 22.0, rc.y + 30.0);
        ui.r.polygon(&[pt(x, y - 12.0), pt(x + 5.0, y), pt(x - 5.0, y)], t.text_faint);
        txta(ui, ty::CAPTION, x, y + 2.0, "N", t.text_faint, Align::Center, 0.0);
    }
    ui.r.pop_clip();
    ui.r.round_rect_stroke(rc, t.radius_control, 1.0, t.border);
}

/// What the row under the picture says about one moment.
fn readings(clip: &Clip, view: View, at: f32) -> Vec<(&'static str, String)> {
    let places = &clip.actors[0].places;
    let i = (at.max(0.0) as usize).min(places.len() - 1);
    let none = || "\u{2013}".to_string();
    let Some(p) = between(places, at) else {
        return vec![
            ("Distance", none()),
            ("Off target", none()),
            ("Turned", none()),
            ("Speed", none()),
            ("In the air", none()),
        ];
    };
    let other = view.partner.and_then(|n| between(&clip.actors[n].places, at));
    let eye = Vec3::new(f64::from(p.at[0]), f64::from(p.at[1] + eye_height(&p)), f64::from(p.at[2]));
    let theirs = other.map(|q| {
        // As wide as hits count.
        let [x, y, z] = q.at.map(f64::from);
        BoxAabb { min: Vec3::new(x - 0.4, y - 0.1, z - 0.4), max: Vec3::new(x + 0.4, y + 1.9, z + 0.4) }
    });
    let before = i.checked_sub(1).map(|b| places[b]).filter(|b| b.is(HERE) && places[i].is(HERE));
    let turned = before.map(|b| {
        let yaw = wrap_degrees(f64::from(places[i].yaw - b.yaw));
        yaw.hypot(f64::from(places[i].pitch - b.pitch))
    });
    let moved =
        before.map(|b| f64::from((places[i].at[0] - b.at[0]).hypot(places[i].at[2] - b.at[2])) * f64::from(SECOND));
    let air = places[..=i].iter().rev().take_while(|p| p.is(HERE) && !p.is(ON_GROUND)).count();
    let text = |v: Option<f64>, d: i32, unit: &str| v.map_or_else(none, |v| format_number(v, d) + unit);
    vec![
        ("Distance", text(theirs.map(|b| b.distance_to(&eye)), 2, " blocks")),
        (
            "Off target",
            text(theirs.map(|b| angle_outside_box(&eye, f64::from(p.yaw), f64::from(p.pitch), &b)), 0, "\u{b0}"),
        ),
        ("Turned", text(turned, 0, "\u{b0} per tick")),
        ("Speed", text(moved, 1, " blocks/s")),
        ("In the air", format_number(air as f64 / f64::from(SECOND), 1) + " s"),
    ]
}

/// The latest evidence of this player that can be watched.
pub fn latest(p: &PlayerRecord) -> Option<&Evidence> {
    if p.clips.is_empty() {
        return None;
    }
    p.evidence.iter().rev().find(|e| p.clip_at(e.tick).is_some())
}

/// Opens the replay of this evidence, from the best side. The Evidence tab of its player shows it.
pub(super) fn open(ctx: &mut Ctx<'_>, p: &PlayerRecord, evidence: u64) {
    let Some(ev) = p.evidence.iter().find(|e| e.id == evidence) else { return };
    let Some(at) = p.clip_at(ev.tick).and_then(|c| c.index_of(ev.tick)) else { return };
    let side = better_from_the_side(ctx.e.checks()[ev.check as usize].base.id);
    ctx.state.replay = Replay {
        player: p.key.clone(),
        evidence,
        at: maxf(0.0, at as f32 - LEAD),
        begins: None,
        playing: true,
        speed: ctx.state.replay.speed,
        // (Whoever watched the last one in 3D wants the next one so as well.)
        side: if ctx.state.replay.side == 2 { 2 } else { i32::from(side) },
        camera: space::Camera::on(ctx.state.replay.camera.seat),
    };
}

/// The same from the Summary of the profile that is on the page, which may be a saved one.
pub fn watch_here(ctx: &mut Ctx<'_>, p: &PlayerRecord, evidence: u64) {
    ctx.state.show_evidence(evidence);
    open(ctx, p, evidence);
}

/// The same from any other place: goes to the player first.
pub fn watch(ctx: &mut Ctx<'_>, p: &PlayerRecord, evidence: u64) {
    ctx.open_player(&p.key, ProfileTab::Evidence);
    ctx.state.selected_evidence = evidence;
    open(ctx, p, evidence);
}

/// "Watch replay" where the seconds around the evidence are kept.
pub fn watch_button(ctx: &mut Ctx<'_>, p: &PlayerRecord, evidence: u64, x: f32, y: f32) -> Option<f32> {
    let ev = p.evidence.iter().find(|e| e.id == evidence)?;
    p.clip_at(ev.tick)?;
    let w = button_width(ctx.ui, "Watch replay", true);
    let rc = Rect::new(x, y, w, 30.0);
    if button(ctx.ui, hash_id("watch-replay"), rc, "Watch replay", ButtonKind::Secondary, Some(Icon::Play)) {
        open(ctx, p, evidence);
    }
    Some(y + 30.0)
}

/// The open replay of this player, in place of the Evidence tab. `false`: none is open.
pub fn draw(ctx: &mut Ctx<'_>, p: &PlayerRecord, area: Rect) -> bool {
    if ctx.state.replay.evidence == LATEST {
        ctx.state.replay.evidence = p.evidence.iter().rev().find(|e| p.clip_at(e.tick).is_some()).map_or(0, |e| e.id);
    }
    let open = &ctx.state.replay;
    if open.evidence == 0 || open.player != p.key {
        return false;
    }
    let found = p.evidence.iter().find(|e| e.id == open.evidence);
    let Some((ev, clip)) = found.and_then(|e| Some((e, p.clip_at(e.tick)?))) else {
        // Newer and stronger evidence took its room.
        ctx.state.replay.evidence = 0;
        return false;
    };
    let t = ctx.ui.th();
    let chk = &ctx.e.checks()[ev.check as usize];
    let ui = &mut *ctx.ui;
    let listed = ctx.state.page == Page::Replays;
    let st = &mut ctx.state.replay;
    let last = clip.len() as f32 - 1.0;
    // While the game goes on, a newer clip can take over that begins at another time: the moment stays the same.
    if let Some(before) = st.begins.filter(|&b| b != clip.tick) {
        st.at += (before - clip.tick) as f32;
    }
    st.begins = Some(clip.tick);

    // Space and the arrows, while nothing else wants them.
    if ui.focus == 0 && !ui.modal {
        if ui.kb_focus == 0 && ui.consume_key(vk::SPACE).is_some() {
            st.playing = !st.playing;
        }
        if ui.kb_focus == 0 {
            for (key, by) in [(vk::LEFT, -1.0), (vk::RIGHT, 1.0)] {
                if let Some((_, shift)) = ui.consume_key(key) {
                    st.at = st.at.round() + if shift { by * 10.0 } else { by };
                    st.playing = false;
                }
            }
        }
    }
    if st.playing {
        st.at += ui.dt * SECOND * SPEEDS[st.speed.clamp(0, 2) as usize];
        if st.at >= last {
            st.playing = false;
        }
    }
    st.at = clampf(st.at, 0.0, last);

    card(ui, area, false, -1.0);
    let (x, w) = (area.x + 18.0, area.w - 36.0);
    // The page Replays has a list beside it, and leads on to the profile.
    let (label, icon) = if listed { ("Profile", Icon::Players) } else { ("Evidence", Icon::Back) };
    let bw = button_width(ui, label, true);
    if button(
        ui,
        hash_id("replay-back"),
        Rect::new(x, area.y + 14.0, bw, 30.0),
        label,
        ButtonKind::Secondary,
        Some(icon),
    ) {
        st.evidence = 0;
        return true;
    }
    let ways = ["Top view".to_string(), "Side view".to_string(), "3D".to_string()];
    let ways_w = 210.0;
    segmented(
        ui,
        hash_id("replay-side"),
        Rect::new(area.r() - 18.0 - ways_w, area.y + 14.0, ways_w, 30.0),
        &ways,
        &mut st.side,
    );
    // The title stands between the two, or below them where that is too narrow.
    let between_w = w - bw - ways_w - 32.0;
    let below = between_w < 240.0;
    let (title_x, title_y, title_w) =
        if below { (x, area.y + 52.0, w) } else { (x + bw + 16.0, area.y + 12.0, between_w) };
    let name_w = txta(ui, ty::BODY_STRONG, title_x, title_y, chk.base.name, t.text, Align::Left, title_w);
    let summary = s(&ev.summary);
    if below {
        let (sx, sw) = (title_x + name_w + 10.0, title_w - name_w - 10.0);
        txta(ui, ty::SMALL, sx, title_y + 1.0, &summary, t.text_muted, Align::Left, sw);
    } else {
        txta(ui, ty::SMALL, title_x, title_y + 18.0, &summary, t.text_muted, Align::Left, title_w);
    }

    // The controls, from below.
    let bar_y = area.b() - 44.0;
    let play = Rect::new(x, bar_y, 34.0, 30.0);
    let icon = if st.playing { Icon::Pause } else { Icon::Play };
    if icon_button(
        ui,
        hash_id("replay-play"),
        play,
        icon,
        if st.playing { "Pause (Space)" } else { "Play (Space)" },
        true,
    ) {
        st.playing = !st.playing;
        if st.playing && st.at >= last {
            st.at = 0.0;
        }
    }
    for (i, (icon, tip, by)) in
        [(Icon::ChevronLeft, "One tick back (Left)", -1.0), (Icon::ChevronRight, "One tick on (Right)", 1.0)]
            .iter()
            .enumerate()
    {
        let rc = Rect::new(play.r() + 6.0 + 30.0 * i as f32, bar_y, 28.0, 30.0);
        if icon_button(ui, hash_id_seed("replay-step", i as u64), rc, *icon, tip, false) {
            st.at = clampf(st.at.round() + by, 0.0, last);
            st.playing = false;
        }
    }
    let speeds = ["1x".to_string(), "0.5x".to_string(), "0.25x".to_string()];
    let speeds_w = 150.0;
    let speeds_x = area.r() - 18.0 - speeds_w;
    segmented(ui, hash_id("replay-speed"), Rect::new(speeds_x, bar_y, speeds_w, 30.0), &speeds, &mut st.speed);
    let marked = clip.index_of(ev.tick).unwrap_or(0) as f32;
    let from = (st.at - marked) / SECOND;
    let when = if from.abs() < 0.025 {
        "0.0 s".to_string()
    } else {
        format!("{}{} s", if from > 0.0 { "+" } else { "\u{2212}" }, format_number(f64::from(from.abs()), 1))
    };
    txta(ui, ty::NUMERIC, speeds_x - 14.0, bar_y + 7.0, &when, t.text_muted, Align::Right, 0.0);
    let track = Rect::new(play.r() + 82.0, bar_y + 12.0, speeds_x - 74.0 - play.r() - 82.0, 14.0);
    let x_of = |tick: f32| track.x + track.w * tick / maxf(1.0, last);
    // Where hits and evidence are, above the bar.
    for h in clip.hits.iter().filter(|h| h.by == 0) {
        let c = if beyond(h) { t.sev_critical } else { t.text_faint };
        ui.r.round_rect(Rect::new(x_of(h.at as f32) - 1.0, bar_y - 3.0, 2.0, 9.0), 1.0, c);
    }
    for e in &p.evidence {
        let Some(i) = clip.index_of(e.tick) else { continue };
        let this = e.id == ev.id;
        let (cx, cy) = (x_of(i as f32), bar_y + 1.0);
        if this {
            ui.r.ring(cx, cy, 7.0, 1.5, t.accent);
        }
        ui.r.diamond(cx, cy, 4.0, t.severity(e.confidence_after));
        let spot = Rect::new(cx - 6.0, cy - 6.0, 12.0, 12.0);
        if ui.hover(&spot) {
            ui.cursor = Cursor::Hand;
            ui.tooltip(hash_id_seed("replay-mark", e.id), &spot, s(&e.summary).into_owned());
            if ui.input.pressed[0] {
                st.at = i as f32;
                st.playing = false;
            }
        }
    }
    let mut at = f64::from(st.at);
    if slider(ui, hash_id("replay-bar"), track, &mut at, 0.0, f64::from(last), 0.05, 0.0, false) {
        st.at = at as f32;
        st.playing = false;
    }

    // What this moment measures.
    let view = View::of(clip, &ev.target, st.side == 1);
    let row_y = bar_y - 58.0;
    let cells = readings(clip, view, st.at);
    let cell_w = w / cells.len() as f32;
    for (i, (label, value)) in cells.iter().enumerate() {
        let cx = x + cell_w * i as f32;
        txta(ui, ty::CAPTION, cx, row_y, label, t.text_faint, Align::Left, cell_w - 8.0);
        txta(ui, ty::NUMERIC, cx, row_y + 15.0, value, t.text, Align::Left, cell_w - 8.0);
    }

    let scene_y = area.y + if below { 80.0 } else { 56.0 };
    let scene = Rect::new(x, scene_y, w, row_y - 10.0 - scene_y);
    if st.side == 2 {
        in_space(ui, clip, view, st, scene);
    } else {
        draw_scene(ui, clip, view, st.at, scene);
    }
    if between(&clip.actors[0].places, st.at).is_none() {
        let l = format!("{} was out of sight", s(&p.name));
        txta(ui, ty::SMALL, scene.cx(), scene.cy() - 8.0, &l, t.text_muted, Align::Center, scene.w - 20.0);
        draw_icon(&mut ui.r, Icon::Eye, scene.cx() - 10.0, scene.cy() - 34.0, 20.0, t.text_faint, 1.6);
    }
    true
}

/// The clip in 3D, with whose eyes it is seen through, and how the camera moves.
fn in_space(ui: &mut Ui, clip: &Clip, view: View, st: &mut Replay, scene: Rect) {
    let t = ui.th();
    let row = Rect::new(scene.x, scene.y, minf(300.0, scene.w), 30.0);
    let mut seat = space::SEATS.iter().position(|(s, _)| *s == st.camera.seat).unwrap_or(0) as i32;
    let names = space::SEATS.map(|(_, name)| name.to_string());
    if segmented(ui, hash_id("replay-seat"), row, &names, &mut seat) {
        st.camera.seat = space::SEATS[seat.clamp(0, 3) as usize].0;
    }
    let free = st.camera.seat == space::Seat::Free;
    let how = if free { "Drag to look, WASD, and Q E to fly" } else { "Free: fly on from here" };
    let how_x = row.r() + 14.0;
    txta(ui, ty::SMALL, how_x, scene.y + 7.0, how, t.text_faint, Align::Left, maxf(0.0, scene.r() - how_x));
    let rc = Rect::new(scene.x, scene.y + 38.0, scene.w, scene.h - 38.0);
    space::draw(ui, clip, view.partner, &mut st.camera, st.at, rc);
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use vigil_formats::clip::Actor;

    fn walk(from: [f32; 3], step: [f32; 3], n: usize) -> Vec<Place> {
        (0..n)
            .map(|i| Place {
                at: [0, 1, 2].map(|k| from[k] + step[k] * i as f32),
                yaw: 170.0 + i as f32 * 5.0,
                pitch: 0.0,
                flags: HERE,
            })
            .collect()
    }

    fn clip() -> Clip {
        let actor = |name: &str, places| Actor { name: name.as_bytes().to_vec(), places };
        Clip {
            actors: vec![
                actor("Suspect", walk([0.0; 3], [0.2, 0.0, 0.0], 20)),
                actor("Bystander", walk([1.0, 0.0, 0.0], [0.2, 0.0, 0.0], 20)),
                actor("Victim", walk([4.0, 0.0, 0.0], [0.2, 0.0, 0.0], 20)),
            ],
            hits: vec![Hit { at: 5, by: 0, on: 2, reach: 3.9, allowed: 3.0, ..Hit::default() }],
            ..Clip::default()
        }
    }

    pub fn evidence() -> Evidence {
        Evidence {
            id: 0,
            tick: 0,
            time_ms: 0.0,
            check: 0,
            indicator: 0,
            weight: 1.0,
            severity: 1.0,
            contribution: 0.0,
            confidence_after: 0.0,
            summary: Text::new(),
            detail: Text::new(),
            target: Text::new(),
            values: Vec::new(),
            envelope: Default::default(),
        }
    }

    /// "Replay" on the Overview: the latest evidence whose seconds are still kept, and no button where there is none.
    #[test]
    fn the_latest_that_can_be_watched() {
        let evidence = |id, tick| Evidence { id, tick, ..evidence() };
        let mut p = PlayerRecord::default();
        p.evidence.extend([evidence(1, 5), evidence(2, 12), evidence(3, 400)]);
        assert!(latest(&p).is_none(), "nothing was kept");
        p.clips.push_back(clip());
        assert_eq!(latest(&p).map(|e| e.id), Some(2), "the third is in no clip");
    }

    /// A saved profile stays on its page, and does not lead to the player of now.
    #[test]
    fn evidence_opens_in_the_profile_on_the_page() {
        use crate::state::AppState;
        for (page, saved) in [(Page::Players, false), (Page::Records, true), (Page::Matches, true)] {
            let mut st = AppState { page, selected_detection: 7, ..AppState::default() };
            st.show_evidence(3);
            assert_eq!((st.page, st.selected_evidence, st.selected_detection), (page, 3, 0));
            assert_eq!(st.snapshot_tab == ProfileTab::Evidence, saved);
            assert_eq!(st.profile_tab == ProfileTab::Evidence, !saved);
        }
    }

    #[test]
    fn whoever_was_hit_is_the_partner() {
        let mut c = clip();
        assert_eq!((partner(&c, b""), partner(&c, b"Bystander")), (Some(2), Some(1)));
        c.hits.clear();
        assert_eq!(partner(&c, b"Victim"), Some(2));
        assert_eq!(partner(&c, b""), Some(1), "else whoever was closest");
    }

    /// A turn over 180° goes the short way.
    #[test]
    fn places_between_two_ticks() {
        let p = between(&clip().actors[0].places, 2.5).unwrap();
        assert!((p.at[0] - 0.5).abs() < 1e-5 && (p.yaw - 182.5).abs() < 1e-3, "{p:?}");
        let mut far = walk([0.0; 3], [0.0; 3], 2);
        (far[0].yaw, far[1].yaw, far[1].at[0]) = (179.0, -179.0, 0.0);
        assert!((between(&far, 0.5).unwrap().yaw - 180.0).abs() < 1e-3);
        far[1].at[0] = 100.0;
        assert_eq!(between(&far, 0.5).unwrap().at[0], 0.0, "a teleport is no way");
        far[0].flags = 0;
        assert!(between(&far, 0.5).is_none());
    }

    #[test]
    fn the_side_view_lies_along_the_way() {
        let v = View::of(&clip(), b"", true);
        assert!(v.along[0].abs() > 0.999, "{v:?}");
        assert!(v.blocks >= NEAREST && v.blocks <= FARTHEST);
    }

    #[test]
    fn a_hit_goes_to_the_nearest_part() {
        let h = Hit { eye: [0.0, 1.62, 0.0], feet: [4.0, 0.0, 0.0], ..Hit::default() };
        assert_eq!(hit_line(&h).1, [3.7, 1.62, 0.0]);
        let h = Hit { reach: 3.91, beside: 87.3, ..Hit::default() };
        assert_eq!(hit_label(&h), "3.91 blocks, looked 87\u{b0} away");
    }
}
