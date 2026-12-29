//! The replay in three dimensions: simple figures on the ground that somebody is known to have stood on, and a camera that the user moves.
//! It is drawn with the interface's own polygons, the farthest first: no world is loaded, and the match goes on meanwhile.

use super::{HIT_STAYS, TRAIL, between, beyond, color_of, eye_height, hit_label, hit_line, tag};
use std::collections::HashSet;
use vigil_detection::types::look_vector;
use vigil_formats::clip::{Clip, HERE, HURT, INVISIBLE, ON_GROUND, Place, SNEAKS, SWINGS};
use vigil_ui::cpp::clampf;
use vigil_ui::gfx::{Color, Point, Rect, pt};
use vigil_ui::widgets::{Cursor, Id, Ui, hash_id};

use crate::state::s;

type V3 = [f32; 3];

/// Nothing nearer to the camera than this is drawn (blocks).
const NEAR: f32 = 0.08;
const FAR: f32 = 64.0;
/// Half of the picture's height, seen from one block away: 70 degrees.
const TALL: f32 = 0.7;
/// Blocks in a second, and with Shift.
const FLIES: f32 = 7.0;
const HURRIES: f32 = 20.0;

/// Where the camera is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Seat {
    #[default]
    Free,
    Behind,
    Suspect,
    Target,
}

pub const SEATS: [(Seat, &str); 4] =
    [(Seat::Free, "Free"), (Seat::Behind, "Behind"), (Seat::Suspect, "Suspect"), (Seat::Target, "Target")];

/// What the user does with the camera; it lasts as long as the replay is open.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Camera {
    pub seat: Seat,
    /// Where a free camera is. None: not placed yet.
    pub eye: Option<V3>,
    pub yaw: f32,
    pub pitch: f32,
    /// The keys that are held, a bit for each of [`KEYS`].
    held: u8,
    /// Shift was held with the last of them.
    fast: bool,
    /// The mouse's last place, while it turns the camera.
    drag: Option<Point>,
}

/// Forward, back, left, right, up, down.
const KEYS: [i32; 6] = [b'W' as i32, b'S' as i32, b'A' as i32, b'D' as i32, b'E' as i32, b'Q' as i32];

fn add(a: V3, b: V3, by: f32) -> V3 {
    [a[0] + b[0] * by, a[1] + b[1] * by, a[2] + b[2] * by]
}
fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn look(yaw: f32, pitch: f32) -> V3 {
    let l = look_vector(f64::from(yaw), f64::from(pitch));
    [l.x as f32, l.y as f32, l.z as f32]
}

/// A camera at `eye`.
struct Lens {
    eye: V3,
    ahead: V3,
    right: V3,
    up: V3,
    rc: Rect,
}

impl Camera {
    /// Not placed yet.
    pub fn on(seat: Seat) -> Camera {
        Camera { seat, ..Camera::default() }
    }
}

impl Lens {
    fn new(eye: V3, yaw: f32, pitch: f32, rc: Rect) -> Lens {
        // (Straight up or down there would be no right.)
        let ahead = look(yaw, clampf(pitch, -89.0, 89.0));
        let flat = look(yaw, 0.0);
        let right = cross(flat, [0.0, 1.0, 0.0]);
        Lens { eye, ahead, right, up: cross(right, ahead), rc }
    }

    /// To the right, up, and away from the camera.
    fn seen_from_here(&self, p: V3) -> V3 {
        let d = add(p, self.eye, -1.0);
        [dot(d, self.right), dot(d, self.up), dot(d, self.ahead)]
    }

    fn on_screen(&self, c: V3) -> Point {
        let px = self.rc.h * 0.5 / TALL / c[2];
        pt(self.rc.cx() + c[0] * px, self.rc.cy() - c[1] * px)
    }

    fn see(&self, p: V3) -> Option<Point> {
        let c = self.seen_from_here(p);
        (c[2] > NEAR).then(|| self.on_screen(c))
    }

    /// What of this face lies before the camera; nothing when all of it is outside the picture.
    fn face(&self, corners: &[V3]) -> Vec<Point> {
        let c: Vec<V3> = corners.iter().map(|&p| self.seen_from_here(p)).collect();
        let mut kept: Vec<V3> = Vec::with_capacity(c.len() + 1);
        for (i, &a) in c.iter().enumerate() {
            let b = c[(i + 1) % c.len()];
            if a[2] > NEAR {
                kept.push(a);
            }
            if (a[2] > NEAR) != (b[2] > NEAR) {
                let f = (NEAR - a[2]) / (b[2] - a[2]);
                kept.push(add(a, add(b, a, -1.0), f));
            }
        }
        let on: Vec<Point> = kept.into_iter().map(|p| self.on_screen(p)).collect();
        let rc = &self.rc;
        let outside = on.iter().all(|p| p.x < rc.x)
            || on.iter().all(|p| p.x > rc.r())
            || on.iter().all(|p| p.y < rc.y)
            || on.iter().all(|p| p.y > rc.b());
        if outside { Vec::new() } else { on }
    }

    fn line(&self, ui: &mut Ui, a: V3, b: V3, width: f32, c: Color) {
        if let [p, q, ..] = self.face(&[a, b])[..] {
            ui.r.line(p.x, p.y, q.x, q.y, width, c, false);
        }
    }
}

/// A box that turns about `joint`: with the body, and before that forward and back.
struct Limb {
    low: V3,
    high: V3,
    joint: V3,
    swing: f32,
    head: bool,
}

/// A player's body in sixteenths of a block, as the game's own model has it; it looks along +z, and +x is its left.
fn limbs(p: &Place, step: f32) -> [Limb; 6] {
    let arm = if p.is(SWINGS) { -70.0 } else { -step };
    let of = |low, high, joint, swing| Limb { low, high, joint, swing, head: false };
    [
        of([0.0, 0.0, -2.0], [4.0, 12.0, 2.0], [0.0, 12.0, 0.0], step),
        of([-4.0, 0.0, -2.0], [0.0, 12.0, 2.0], [0.0, 12.0, 0.0], -step),
        of([-4.0, 12.0, -2.0], [4.0, 24.0, 2.0], [0.0, 12.0, 0.0], if p.is(SNEAKS) { 25.0 } else { 0.0 }),
        of([4.0, 12.0, -2.0], [8.0, 24.0, 2.0], [0.0, 22.0, 0.0], step),
        of([-8.0, 12.0, -2.0], [-4.0, 24.0, 2.0], [0.0, 22.0, 0.0], arm),
        Limb { head: true, ..of([-4.0, 24.0, -4.0], [4.0, 32.0, 4.0], [0.0, 24.0, 0.0], p.pitch) },
    ]
}

/// The corners of each side of a box, counterclockwise from outside, and how light it is.
const SIDES: [([usize; 4], f32); 6] = [
    ([2, 3, 7, 6], 1.0),
    ([0, 4, 5, 1], 0.45),
    ([4, 6, 7, 5], 0.86),
    ([0, 1, 3, 2], 0.86),
    ([1, 5, 7, 3], 0.70),
    ([0, 2, 6, 4], 0.70),
];

struct Face {
    points: Vec<Point>,
    far: f32,
    color: Color,
}

/// How far this player has walked until now: their legs move with it.
fn walked(places: &[Place], at: f32) -> f32 {
    let i = (at.max(0.0) as usize).min(places.len().saturating_sub(1));
    let step = |k: usize| {
        let (a, b) = (&places[k], &places[k + 1]);
        let far = (a.at[0] - b.at[0]).hypot(a.at[2] - b.at[2]);
        if a.is(HERE) && b.is(HERE) && far < 2.0 { far } else { 0.0 }
    };
    (0..i).map(step).sum::<f32>()
}

fn figure(p: &Place, stride: f32, lens: &Lens, c: Color, faces: &mut Vec<Face>) {
    let size = 1.8 / 32.0;
    let (sin, cos) = p.yaw.to_radians().sin_cos();
    let c = if p.is(INVISIBLE) { c.alpha(0.35) } else { c };
    for limb in limbs(p, stride) {
        let (up, along) = limb.swing.to_radians().sin_cos();
        let corner = |i: usize| -> V3 {
            let pick = |k: usize, bit: usize| if i & bit != 0 { limb.high[k] } else { limb.low[k] };
            let v = add([pick(0, 4), pick(1, 2), pick(2, 1)], limb.joint, -1.0);
            // Forward and back about the joint: what is above it leans forward with a positive angle, what is below it goes back.
            let v = add([v[0], v[1] * along - v[2] * up, v[2] * along + v[1] * up], limb.joint, 1.0);
            let v = v.map(|x| x * size);
            // Yaw 0 looks along +z and turns to -x.
            add(p.at, [v[0] * cos - v[2] * sin, v[1], v[2] * cos + v[0] * sin], 1.0)
        };
        let corners: [V3; 8] = std::array::from_fn(corner);
        for (side, light) in SIDES {
            let quad = side.map(|k| corners[k]);
            let out = cross(add(quad[1], quad[0], -1.0), add(quad[2], quad[0], -1.0));
            if dot(out, add(lens.eye, quad[0], -1.0)) <= 0.0 {
                continue;
            }
            let points = lens.face(&quad);
            if points.len() < 3 {
                continue;
            }
            let far = quad.iter().map(|&q| lens.seen_from_here(q)[2]).sum::<f32>() * 0.25;
            let color = c.darker(1.0 - light * if limb.head { 1.0 } else { 0.9 });
            faces.push(Face { points, far, color });
        }
    }
}

/// The blocks that somebody is known to have stood on: the block's corner, and how high.
fn floor(clip: &Clip) -> Vec<V3> {
    let origin = clip.origin.map(|o| (o - o.floor()) as f32);
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for p in clip.actors.iter().flat_map(|a| &a.places).filter(|p| p.is(HERE) && p.is(ON_GROUND)) {
        let cell = [0, 2].map(|k| (p.at[k] + origin[k]).floor());
        if seen.insert((cell[0] as i32, cell[1] as i32, (p.at[1] * 16.0).round() as i32)) {
            out.push([cell[0] - origin[0], p.at[1], cell[1] - origin[2]]);
        }
    }
    out
}

/// A faint net of the world's blocks at the height on which the suspect stands or last stood, so that there is a ground where nobody walked.
fn grid(ui: &mut Ui, clip: &Clip, lens: &Lens, ground: &[V3], at: f32) {
    const HALF: i32 = 16;
    let places = &clip.actors[0].places;
    let now = (at.max(0.0) as usize).min(places.len() - 1);
    let stood = |p: &&Place| p.is(HERE) && p.is(ON_GROUND);
    let on = places[..=now].iter().rev().find(stood).or_else(|| places.iter().find(stood));
    let Some(high) = on.map(|p| p.at[1]).or(ground.first().map(|p| p[1])) else { return };
    let middle = between(places, at).or(on.copied()).unwrap_or_default().at;
    let (c, origin) = (ui.th().text_faint, clip.origin.map(|o| (o - o.floor()) as f32));
    // (A little below: the ground that is known lies on it.)
    let corner = [0, 2].map(|k| (middle[k] + origin[k]).floor() - origin[k]);
    let point = |x: i32, z: i32| [corner[0] + x as f32, high - 0.02, corner[1] + z as f32];
    for n in -HALF..=HALF {
        let c = c.alpha(0.30 * (1.0 - n.abs() as f32 / (HALF + 1) as f32));
        lens.line(ui, point(n, -HALF), point(n, HALF), 1.0, c);
        lens.line(ui, point(-HALF, n), point(HALF, n), 1.0, c);
    }
}

/// Behind and above both, with both in the picture.
fn first_place(clip: &Clip, partner: Option<usize>, at: f32) -> (V3, f32, f32) {
    let places = &clip.actors[0].places;
    let here = between(places, at).or_else(|| places.iter().copied().find(|p| p.is(HERE))).unwrap_or_default();
    let other = partner
        .and_then(|i| between(&clip.actors[i].places, at))
        .map_or(add(here.at, look(here.yaw, 0.0), 3.0), |p| p.at);
    let (dx, dz) = (other[0] - here.at[0], other[2] - here.at[2]);
    let apart = clampf(dx.hypot(dz), 0.0, 14.0);
    // From the side of the line between them, a little turned.
    let along = if apart > 0.3 { (-dx).atan2(dz).to_degrees() } else { here.yaw };
    let yaw = along + 65.0;
    let middle = add(here.at, add(other, here.at, -1.0), 0.5);
    let pitch = 24.0;
    let eye = add(add(middle, [0.0, 1.0, 0.0], 1.0), look(yaw, pitch), -(5.0 + apart * 0.8));
    (eye, yaw, pitch)
}

/// The mouse, the wheel and the keys move the camera.
fn steer(ui: &mut Ui, cam: &mut Camera, id: Id, rc: Rect) {
    let on = ui.hover(&rc);
    let (mouse, dt) = (pt(ui.input.mx, ui.input.my), ui.dt);
    if on && ui.input.pressed[0] {
        cam.drag = Some(mouse);
        ui.active = id;
    }
    if !ui.input.down[0] {
        if cam.drag.take().is_some() && ui.active == id {
            ui.active = 0;
        }
    } else if let Some(from) = cam.drag {
        cam.yaw += (mouse.x - from.x) * 0.35;
        cam.pitch = clampf(cam.pitch + (mouse.y - from.y) * 0.35, -89.0, 89.0);
        cam.drag = Some(mouse);
    }
    if on || cam.drag.is_some() {
        ui.cursor = Cursor::Hand;
    }
    let mut eye = cam.eye.unwrap_or_default();
    if on && ui.input.wheel != 0.0 {
        eye = add(eye, look(cam.yaw, cam.pitch), ui.input.wheel * 0.9);
        ui.input.wheel = 0.0;
    }
    if ui.focus == 0 && !ui.modal {
        for k in &ui.input.keys {
            cam.fast = k.shift;
            let Some(i) = KEYS.iter().position(|&vk| vk == k.vk) else { continue };
            if k.down && !k.ctrl { cam.held |= 1 << i } else { cam.held &= !(1 << i) }
        }
        ui.input.keys.retain(|k| k.ctrl || !KEYS.contains(&k.vk));
    } else {
        cam.held = 0;
    }
    if cam.held != 0 {
        let way = |plus: usize, minus: usize| f32::from(cam.held >> plus & 1) - f32::from(cam.held >> minus & 1);
        let ahead = look(cam.yaw, 0.0);
        let by = dt * if cam.fast { HURRIES } else { FLIES };
        eye = add(eye, ahead, way(0, 1) * by);
        eye = add(eye, cross(ahead, [0.0, 1.0, 0.0]), way(3, 2) * by);
        eye[1] += way(4, 5) * by;
    }
    cam.eye = Some(eye);
}

/// The clip as it was at the tick `at`, in `rc`, from where the camera is.
pub fn draw(ui: &mut Ui, clip: &Clip, partner: Option<usize>, cam: &mut Camera, at: f32, rc: Rect) {
    let t = ui.th();
    if clip.is_empty() || rc.w < 20.0 || rc.h < 20.0 {
        return;
    }
    if cam.eye.is_none() {
        let (eye, yaw, pitch) = first_place(clip, partner, at);
        (cam.eye, cam.yaw, cam.pitch) = (Some(eye), yaw, pitch);
    }
    let whose = match cam.seat {
        Seat::Free => None,
        Seat::Behind | Seat::Suspect => Some(0),
        Seat::Target => partner,
    };
    let from = whose.and_then(|i| Some((i, between(&clip.actors[i].places, at)?)));
    let mut inside = None;
    if let Some((i, p)) = from {
        let eye = add(p.at, [0.0, eye_height(&p), 0.0], 1.0);
        // (Whoever goes back to the free camera goes on from here.)
        (cam.yaw, cam.pitch) = (p.yaw, p.pitch);
        cam.eye = Some(if cam.seat == Seat::Behind {
            add(add(eye, look(p.yaw, p.pitch), -4.0), [0.0, 0.6, 0.0], 1.0)
        } else {
            inside = Some(i);
            eye
        });
        (cam.held, cam.drag) = (0, None);
    } else {
        steer(ui, cam, hash_id("replay-camera"), rc);
    }
    let lens = Lens::new(cam.eye.unwrap_or_default(), cam.yaw, cam.pitch, rc);

    ui.r.round_rect_gradient(rc, t.radius_control, t.inset.mix(&t.accent, 0.10), t.inset);
    ui.r.push_clip(rc);
    let ground = floor(clip);
    grid(ui, clip, &lens, &ground, at);
    let mut tiles: Vec<(f32, V3)> =
        floor(clip).into_iter().map(|p| (lens.seen_from_here(add(p, [0.5, 0.0, 0.5], 1.0))[2], p)).collect();
    tiles.retain(|t| t.0 > -1.0 && t.0 < FAR);
    tiles.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (far, p) in &tiles {
        let quad = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]].map(|[x, z]| add(*p, [x, 0.0, z], 1.0));
        let points = lens.face(&quad);
        if points.len() < 3 {
            continue;
        }
        let fades = clampf(1.0 - far / FAR, 0.0, 1.0);
        ui.r.polygon(&points, t.surface_raised.mix(&t.text_faint, 0.22).alpha(0.95 * fades));
        ui.r.polyline(&points, 1.0, t.border.alpha(1.4 * fades), true);
    }
    for (i, a) in clip.actors.iter().enumerate().filter(|(i, _)| Some(*i) != inside) {
        let c = color_of(i, partner, &t);
        let last = (at.max(0.0) as usize).min(a.places.len().saturating_sub(1));
        for k in last.saturating_sub(TRAIL)..last {
            let (p, q) = (&a.places[k], &a.places[k + 1]);
            if p.is(HERE) && q.is(HERE) && (0..3).all(|n| (p.at[n] - q.at[n]).abs() < 8.0) {
                let new = 1.0 - (last - k) as f32 / TRAIL as f32;
                lens.line(
                    ui,
                    add(p.at, [0.0, 0.03, 0.0], 1.0),
                    add(q.at, [0.0, 0.03, 0.0], 1.0),
                    2.0,
                    c.alpha(0.6 * new),
                );
            }
        }
    }
    let mut faces = Vec::new();
    let mut heads = Vec::new();
    for (i, a) in clip.actors.iter().enumerate().filter(|(i, _)| Some(*i) != inside) {
        let Some(p) = between(&a.places, at) else { continue };
        let c = color_of(i, partner, &t);
        let hurt = if p.is(HURT) { c.mix(&t.sev_critical, 0.55) } else { c };
        let moves = walked(&a.places, at) - walked(&a.places, at - 3.0);
        let stride = (walked(&a.places, at) * 3.2).sin() * clampf(moves * 60.0, 0.0, 40.0);
        figure(&p, stride, &lens, hurt, &mut faces);
        let eye = add(p.at, [0.0, eye_height(&p), 0.0], 1.0);
        if i == 0 || Some(i) == partner {
            lens.line(ui, eye, add(eye, look(p.yaw, p.pitch), 3.0), 1.5, c.alpha(0.8));
        }
        heads.push((i, add(p.at, [0.0, 2.05, 0.0], 1.0)));
    }
    faces.sort_by(|a, b| b.far.total_cmp(&a.far));
    for f in &faces {
        ui.r.polygon(&f.points, f.color);
    }
    let mut taken = Vec::new();
    let shown: Vec<_> = clip.hits.iter().filter(|h| (0.0..HIT_STAYS).contains(&(at - h.at as f32))).collect();
    let mut said = Vec::new();
    for h in shown.iter().rev() {
        let (a, b) = hit_line(h);
        let left = 1.0 - (at - h.at as f32) / HIT_STAYS;
        let c = if beyond(h) { t.sev_critical } else { t.text };
        let own = h.by == 0;
        lens.line(ui, a, b, if own { 2.5 } else { 1.5 }, c.alpha((0.35 + 0.65 * left) * if own { 1.0 } else { 0.35 }));
        if let Some(q) = lens.see(b).filter(|q| rc.contains(q.x, q.y)) {
            ui.r.circle(q.x, q.y, 3.0 + 3.0 * left, c);
            if own && !said.contains(&h.on) {
                said.push(h.on);
                tag(ui, q.x, q.y + 12.0, &hit_label(h), c, rc, &mut taken, &t);
            }
        }
    }
    for (i, head) in heads {
        if let Some(p) = lens.see(head).filter(|p| rc.contains(p.x, p.y)) {
            tag(ui, p.x, p.y - 18.0, &s(&clip.actors[i].name), color_of(i, partner, &t), rc, &mut taken, &t);
        }
    }
    ui.r.pop_clip();
    ui.r.round_rect_stroke(rc, t.radius_control, 1.0, t.border);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lens(eye: V3, yaw: f32, pitch: f32) -> Lens {
        Lens::new(eye, yaw, pitch, Rect::new(0.0, 0.0, 200.0, 100.0))
    }

    /// As in the game: yaw 0 looks to the south (+z), and then west (-x) is to the right.
    #[test]
    fn the_camera_looks_as_a_player_does() {
        let l = lens([0.0; 3], 0.0, 0.0);
        let p = l.see([0.0, 0.0, 5.0]).unwrap();
        assert!((p.x - 100.0).abs() < 1e-3 && (p.y - 50.0).abs() < 1e-3);
        assert!(l.see([-1.0, 0.0, 5.0]).unwrap().x > 100.0, "west");
        assert!(l.see([0.0, 1.0, 5.0]).unwrap().y < 50.0, "up");
        assert!(l.see([0.0, 0.0, -5.0]).is_none(), "behind");
        assert!(lens([0.0; 3], 90.0, 0.0).see([-5.0, 0.0, 0.0]).is_some(), "yaw 90 looks to the west");
        let down = lens([0.0, 10.0, 0.0], 0.0, 90.0);
        assert!(down.see([0.0; 3]).is_some());
    }

    #[test]
    fn a_face_is_cut_at_the_camera() {
        let l = lens([0.0, 1.0, 0.0], 0.0, 0.0);
        let ground = [[-1.0, 0.0, -4.0], [1.0, 0.0, -4.0], [1.0, 0.0, 4.0], [-1.0, 0.0, 4.0]];
        let on = l.face(&ground);
        assert_eq!(on.len(), 4);
        assert!(on.iter().all(|p| p.x.is_finite() && p.y > 50.0));
        assert!(l.face(&ground.map(|p| [p[0], p[1], p[2] - 10.0])).is_empty());
    }

    /// Of a body only what faces the camera is drawn, and it is as large as a player.
    #[test]
    fn a_figure_is_seen_from_outside() {
        for yaw in [0.0f32, 37.0, 180.0, 275.0] {
            let p = Place { at: [0.0, 0.0, 6.0], yaw, flags: HERE, ..Place::default() };
            let l = lens([0.0, 0.9, 0.0], 0.0, 0.0);
            let mut faces = Vec::new();
            figure(&p, 0.0, &l, Color::rgb(0xffffff), &mut faces);
            assert!((6..=18).contains(&faces.len()), "{} faces", faces.len());
            // The nearest side of a box is nearer than its middle; so is every face that is shown.
            assert!(faces.iter().all(|f| f.far < 6.5), "yaw {yaw}");
            let ys = faces.iter().flat_map(|f| &f.points).map(|p| p.y);
            let (top, bottom) = ys.fold((f32::MAX, f32::MIN), |(a, b), y| (a.min(y), b.max(y)));
            let tall = 1.8 * 50.0 / TALL / 6.0;
            assert!((bottom - top - tall).abs() < 3.0, "{} is not {tall}", bottom - top);
        }
    }

    #[test]
    fn the_ground_is_where_somebody_stood() {
        let place = |x: f32, y: f32, flags| Place { at: [x, y, 0.0], flags, ..Place::default() };
        let places = vec![
            place(0.0, 0.0, HERE | ON_GROUND),
            place(0.2, 0.0, HERE | ON_GROUND),
            place(1.0, 1.0, HERE),
            place(2.0, 0.0, HERE | ON_GROUND),
        ];
        let clip = Clip {
            origin: [10.5, 64.0, -3.25],
            actors: vec![vigil_formats::clip::Actor { name: b"A".to_vec(), places }],
            ..Clip::default()
        };
        assert_eq!(floor(&clip), [[-0.5, 0.0, -0.75], [1.5, 0.0, -0.75]]);
    }
}
