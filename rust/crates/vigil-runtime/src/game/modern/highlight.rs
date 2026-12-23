//! Where the suspects are on the screen in a modern Minecraft. 1.8.9 calls Vigil while it draws the world, and Vigil draws the highlight into
//! it (`game/world_render.rs`). 1.21.11 has no such place, and other mods change how it draws; so when a frame is done, the places
//! are worked out from the camera that it was drawn with, and the interface draws on top (`vigil_app::marked`).
//!
//! What stands in the way would not hide such a drawing. So a suspect has one only while the player can see them: the game is asked for a
//! free line from the player's eyes to their feet, middle or head.

use super::ids::{Find, bindings, float, object, yes};
use crate::game::chat_language::HighlightStyle;
use crate::game::sampler::BindingReport;
use crate::log;
use vigil_app::marked::{MOST, Marked};
use vigil_jni::jni::{Arg, Fid, Jni, Mid, Obj, jni_failed};

bindings! {
    c"net/minecraft/client/Minecraft" {
        field player = c"player" c"Lnet/minecraft/client/player/LocalPlayer;";
        field level = c"level" c"Lnet/minecraft/client/multiplayer/ClientLevel;";
        field screen = c"screen" c"Lnet/minecraft/client/gui/screens/Screen;" [before V26_2];
        field gui = c"gui" c"Lnet/minecraft/client/gui/Gui;" [since V26_2];
        field options = c"options" c"Lnet/minecraft/client/Options;";
        field renderer = c"gameRenderer" c"Lnet/minecraft/client/renderer/GameRenderer;";
        method delta = c"getDeltaTracker" c"()Lnet/minecraft/client/DeltaTracker;";
    }
    c"net/minecraft/client/gui/Gui" {
        method gui_screen = c"screen" c"()Lnet/minecraft/client/gui/screens/Screen;" [since V26_2];
    }
    c"net/minecraft/client/DeltaTracker" {
        method part_of_tick = c"getGameTimeDeltaPartialTick" c"(Z)F";
    }
    c"net/minecraft/client/Options" {
        method view_bobbing = c"bobView" c"()Lnet/minecraft/client/OptionInstance;";
    }
    c"net/minecraft/client/OptionInstance" {
        method option_value = c"get" c"()Ljava/lang/Object;";
    }
    c"java/lang/Boolean" {
        method is_on = c"booleanValue" c"()Z";
    }
    c"net/minecraft/client/renderer/GameRenderer" {
        method camera = c"getMainCamera" c"()Lnet/minecraft/client/Camera;";
        method field_of_view = c"getFov" c"(Lnet/minecraft/client/Camera;FZ)F" [before V26_1_2];
        method projection = c"getProjectionMatrix" c"(F)Lorg/joml/Matrix4f;" [before V26_1_2];
        method shake = c"bobHurt" c"(Lcom/mojang/blaze3d/vertex/PoseStack;F)V" [before V26_1_2];
        method bob = c"bobView" c"(Lcom/mojang/blaze3d/vertex/PoseStack;F)V" [before V26_1_2];
        method frame = c"getGameRenderState" c"()Lnet/minecraft/client/renderer/state/GameRenderState;" [since V26_1_2];
        method shake_frame = c"bobHurt" c"(Lnet/minecraft/client/renderer/state/level/CameraRenderState;Lcom/mojang/blaze3d/vertex/PoseStack;)V" [since V26_1_2];
        method bob_frame = c"bobView" c"(Lnet/minecraft/client/renderer/state/level/CameraRenderState;Lcom/mojang/blaze3d/vertex/PoseStack;)V" [since V26_1_2];
    }
    c"net/minecraft/client/renderer/state/GameRenderState" {
        field frame_level = c"levelRenderState" c"Lnet/minecraft/client/renderer/state/level/LevelRenderState;" [since V26_1_2];
    }
    c"net/minecraft/client/renderer/state/level/LevelRenderState" {
        field frame_camera = c"cameraRenderState" c"Lnet/minecraft/client/renderer/state/level/CameraRenderState;" [since V26_1_2];
    }
    c"net/minecraft/client/renderer/state/level/CameraRenderState" {
        field frame_projection = c"projectionMatrix" c"Lorg/joml/Matrix4f;" [since V26_1_2];
    }
    c"com/mojang/blaze3d/vertex/PoseStack" {
        class poses;
        method new_poses = c"<init>" c"()V";
        method last_pose = c"last" c"()Lcom/mojang/blaze3d/vertex/PoseStack$Pose;";
    }
    c"com/mojang/blaze3d/vertex/PoseStack$Pose" {
        method pose_matrix = c"pose" c"()Lorg/joml/Matrix4f;";
    }
    c"org/joml/Matrix4f" {
        class matrix [since V26_1_2];
        method new_copy = c"<init>" c"(Lorg/joml/Matrix4fc;)V" [since V26_1_2];
        method times = c"mul" c"(Lorg/joml/Matrix4fc;)Lorg/joml/Matrix4f;";
        method m00 = c"m00" c"()F";
        method m01 = c"m01" c"()F";
        method m03 = c"m03" c"()F";
        method m10 = c"m10" c"()F";
        method m11 = c"m11" c"()F";
        method m13 = c"m13" c"()F";
        method m20 = c"m20" c"()F";
        method m21 = c"m21" c"()F";
        method m23 = c"m23" c"()F";
        method m30 = c"m30" c"()F";
        method m31 = c"m31" c"()F";
        method m33 = c"m33" c"()F";
    }
    c"net/minecraft/client/Camera" {
        method eye = c"position" c"()Lnet/minecraft/world/phys/Vec3;";
        method turned = c"rotation" c"()Lorg/joml/Quaternionf;";
    }
    c"org/joml/Quaternionf" {
        method qx = c"x" c"()F";
        method qy = c"y" c"()F";
        method qz = c"z" c"()F";
        method qw = c"w" c"()F";
    }
    c"net/minecraft/world/phys/Vec3" {
        field x = c"x" c"D";
        field y = c"y" c"D";
        field z = c"z" c"D";
    }
    c"net/minecraft/world/level/Level" {
        method entity = c"getEntity" c"(I)Lnet/minecraft/world/entity/Entity;";
    }
    c"net/minecraft/world/entity/Entity" {
        method shown_at = c"getPosition" c"(F)Lnet/minecraft/world/phys/Vec3;";
        method width = c"getBbWidth" c"()F";
        method height = c"getBbHeight" c"()F";
        method invisible_to = c"isInvisibleTo" c"(Lnet/minecraft/world/entity/player/Player;)Z";
    }
    c"net/minecraft/world/entity/LivingEntity" {
        method free_line = c"hasLineOfSight" c"(Lnet/minecraft/world/entity/Entity;Lnet/minecraft/world/level/ClipContext$Block;Lnet/minecraft/world/level/ClipContext$Fluid;D)Z";
    }
    c"net/minecraft/world/level/ClipContext$Block" {
        value what_hides = c"VISUAL" c"Lnet/minecraft/world/level/ClipContext$Block;";
    }
    c"net/minecraft/world/level/ClipContext$Fluid" {
        value no_fluid = c"NONE" c"Lnet/minecraft/world/level/ClipContext$Fluid;";
    }
    c"net/minecraft/client/gui/screens/ChatScreen" {
        class chat_screen;
    }
}

/// A place as the game's projection gives it: x and y still to be divided by the third, how far in front of the eye it is.
type Seen = [f64; 3];

/// How the frame was drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Lens {
    /// The projection with the bobbing of the view: what x, y and depth take from the place's x, y, z and from 1.
    rows: [[f64; 4]; 3],
    /// The camera's turn, a quaternion.
    turn: [f64; 4],
    eye: [f64; 3],
}

impl Lens {
    fn see(&self, place: [f64; 3]) -> Seen {
        let from_eye: [f64; 3] = std::array::from_fn(|k| place[k] - self.eye[k]);
        // Turned back by the camera's turn: v + 2w(u × v) + 2u × (u × v), where u is its vector the other way round.
        let cross = |a: [f64; 3], b: [f64; 3]| {
            [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
        };
        let u = [-self.turn[0], -self.turn[1], -self.turn[2]];
        let once = cross(u, from_eye);
        let twice = cross(u, once);
        let v: [f64; 3] = std::array::from_fn(|k| from_eye[k] + 2.0 * (self.turn[3] * once[k] + twice[k]));
        self.rows.map(|r| r[0] * v[0] + r[1] * v[1] + r[2] * v[2] + r[3])
    }
}

/// Nearer than this is behind the eye.
const NEAR: f64 = 0.05;

fn on_screen([x, y, depth]: Seen) -> [f32; 2] {
    [(0.5 + 0.5 * x / depth) as f32, (0.5 - 0.5 * y / depth) as f32]
}

/// The part of an edge in front of the eye, and not far beyond the screen's borders.
fn edge(a: Seen, b: Seen) -> Option<[f32; 4]> {
    let within: [fn(Seen) -> f64; 5] =
        [|s| s[2] - NEAR, |s| 2.0 * s[2] - s[0], |s| 2.0 * s[2] + s[0], |s| 2.0 * s[2] - s[1], |s| 2.0 * s[2] + s[1]];
    let (mut from, mut to) = (0.0f64, 1.0f64);
    for side in within {
        let (p, q) = (side(a), side(b));
        if p < 0.0 && q < 0.0 {
            return None;
        } else if p < 0.0 {
            from = from.max(p / (p - q));
        } else if q < 0.0 {
            to = to.min(p / (p - q));
        }
    }
    if from >= to {
        return None;
    }
    let at = |t: f64| on_screen(std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t));
    let ([x0, y0], [x1, y1]) = (at(from), at(to));
    Some([x0, y0, x1, y1])
}

/// The polygon around all these points.
fn around(mut points: Vec<[f32; 2]>) -> Vec<[f32; 2]> {
    points.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    points.dedup();
    let half = |points: &mut dyn Iterator<Item = [f32; 2]>| {
        let mut out: Vec<[f32; 2]> = Vec::new();
        for p in points {
            while let [.., a, b] = out[..] {
                if (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]) > 0.0 {
                    break;
                }
                out.pop();
            }
            out.push(p);
        }
        out.pop();
        out
    };
    let mut whole = half(&mut points.iter().copied());
    whole.extend(half(&mut points.iter().rev().copied()));
    whole
}

/// What is drawn of a suspect who stands there; None: nothing of them is on the screen.
fn mark(lens: &Lens, [x, y, z]: [f64; 3], width: f64, height: f64, s: &HighlightStyle, line: f32) -> Option<Marked> {
    let corner = |k: usize| {
        let side = |bit: usize| if k & bit == 0 { -width / 2.0 } else { width / 2.0 };
        lens.see([x + side(1), y + if k & 2 == 0 { 0.0 } else { height }, z + side(4)])
    };
    let corners: [Seen; 8] = std::array::from_fn(corner);
    let mut edges = Vec::new();
    for k in 0..8 {
        edges
            .extend([1, 2, 4].iter().filter(|bit| k & **bit == 0).filter_map(|bit| edge(corners[k], corners[k | bit])));
    }
    let whole = corners.iter().all(|c| c[2] >= NEAR);
    // As far above the head as in 1.8.9, and one of its units is as large.
    let middle = lens.see([x, y + height + 0.55, z]);
    let unit = 0.025 * self::length(&lens.rows[1][..3]) / (2.0 * middle[2]);
    let marker = (s.marker && (s.tier > 0 || s.confirmed) && middle[2] >= NEAR && middle[2] > middle[0].abs() / 2.0)
        .then(|| on_screen(middle))
        .map(|[x, y]| [x, y, unit as f32]);
    if edges.is_empty() && marker.is_none() {
        return None;
    }
    Some(Marked {
        edges,
        outline: if whole { around(corners.map(on_screen).to_vec()) } else { Vec::new() },
        marker,
        fill: s.fill_alpha,
        width: line,
        colors: [s.rgb, s.ring_rgb, s.verdict_rgb],
        tier: s.tier,
        confidence: s.confidence,
        confirmed: s.confirmed,
    })
}

fn length(v: &[f64]) -> f64 {
    v.iter().map(|x| x * x).sum::<f64>().sqrt()
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Highlight {
    ids: Option<Ids>,
}

impl Highlight {
    /// The suspects as they are on the screen now, the nearest last. On the game's thread, when a frame has been drawn.
    pub fn marked(
        &mut self,
        env: &dyn Jni,
        mc: Obj,
        find: Find,
        suspects: &[(i32, HighlightStyle)],
        line: f32,
    ) -> Vec<Marked> {
        let d = *self.ids.get_or_insert_with(|| {
            let mut report = BindingReport::default();
            let ids = Ids::find(env, find, &mut report);
            let missing =
                if report.notes.is_empty() { String::new() } else { format!("; {}", report.notes.join(", ")) };
            let found = format!("highlight: {} of {}{missing}", report.total - report.missing, report.total);
            log::write(b"runtime", found.as_bytes());
            ids
        });
        let mut all: Vec<(f64, Marked)> = Vec::new();
        if env.push_local_frame(32) != 0 {
            jni_failed(env);
            return Vec::new();
        }
        if let Some(scene) = Scene::now(env, mc, d) {
            for (id, style) in suspects.iter().take(MOST) {
                if env.push_local_frame(16) != 0 {
                    jni_failed(env);
                    break;
                }
                all.extend(scene.suspect(*id, style, line));
                env.pop_local_frame(Obj::NULL);
            }
        }
        env.pop_local_frame(Obj::NULL);
        all.sort_by(|a, b| b.0.total_cmp(&a.0));
        all.into_iter().map(|(_, m)| m).collect()
    }
}

/// What a thing has in a field, or null.
fn part(env: &dyn Jni, of: Obj, id: Fid) -> Obj {
    if of.is_null() || id.is_null() {
        return Obj::NULL;
    }
    let value = env.get_object_field(of, id);
    if jni_failed(env) { Obj::NULL } else { value }
}

/// The game at the end of a frame.
struct Scene<'a> {
    env: &'a dyn Jni,
    d: Ids,
    player: Obj,
    level: Obj,
    part: f32,
    lens: Lens,
}

impl Scene<'_> {
    /// None: no world is shown, or a screen covers it (the chat does not).
    fn now(env: &dyn Jni, mc: Obj, d: Ids) -> Option<Scene<'_>> {
        let field = |id: Fid| part(env, mc, id);
        let (player, level) = (field(d.player), field(d.level));
        let screen =
            if d.gui_screen.is_null() { field(d.screen) } else { object(env, field(d.gui), d.gui_screen, &[]) };
        if player.is_null() || level.is_null() || d.chat_screen.is_null() {
            return None;
        }
        if !screen.is_null() && !env.is_instance_of(screen, d.chat_screen) {
            return None;
        }
        let part = float(env, object(env, mc, d.delta, &[]), d.part_of_tick, &[Arg::Z(true)])?;
        let lens = Scene::lens(env, &d, field(d.renderer), field(d.options), part)?;
        Some(Scene { env, d, player, level, part, lens })
    }

    /// The game's own projection of this frame, asked for in the way it asks itself (`GameRenderer.renderLevel`).
    fn lens(env: &dyn Jni, d: &Ids, renderer: Obj, options: Obj, part: f32) -> Option<Lens> {
        let camera = object(env, renderer, d.camera, &[]);
        let since_26 = !d.frame.is_null();
        let (shake, bob) = if since_26 { (d.shake_frame, d.bob_frame) } else { (d.shake, d.bob) };
        if camera.is_null() || d.poses.is_null() || d.new_poses.is_null() || shake.is_null() || bob.is_null() {
            return None;
        }
        // Since 26.1 the game works a frame out before it draws it, and keeps that. The matrix is needed changed, so in a copy.
        let frame = if since_26 {
            let level = self::part(env, object(env, renderer, d.frame, &[]), d.frame_level);
            self::part(env, level, d.frame_camera)
        } else {
            Obj::NULL
        };
        let matrix = if since_26 {
            let kept = self::part(env, frame, d.frame_projection);
            if kept.is_null() || d.matrix.is_null() || d.new_copy.is_null() {
                return None;
            }
            env.new_object(d.matrix, d.new_copy, &[Arg::L(kept)])
        } else {
            let angle = float(env, renderer, d.field_of_view, &[Arg::L(camera), Arg::F(part), Arg::Z(true)])?;
            object(env, renderer, d.projection, &[Arg::F(angle)])
        };
        if jni_failed(env) || matrix.is_null() {
            return None;
        }
        let poses = env.new_object(d.poses, d.new_poses, &[]);
        if jni_failed(env) || poses.is_null() {
            return None;
        }
        let args = if since_26 { [Arg::L(frame), Arg::L(poses)] } else { [Arg::L(poses), Arg::F(part)] };
        env.call_void_method(renderer, shake, &args);
        if jni_failed(env) {
            return None;
        }
        let bobbing = object(env, object(env, options, d.view_bobbing, &[]), d.option_value, &[]);
        if !bobbing.is_null() && yes(env, bobbing, d.is_on) {
            env.call_void_method(renderer, bob, &args);
            if jni_failed(env) {
                return None;
            }
        }
        let pose = object(env, object(env, poses, d.last_pose, &[]), d.pose_matrix, &[]);
        let whole = object(env, matrix, d.times, &[Arg::L(pose)]);
        let rows = [[d.m00, d.m10, d.m20, d.m30], [d.m01, d.m11, d.m21, d.m31], [d.m03, d.m13, d.m23, d.m33]];
        let numbers = |of: Obj, ids: [Mid; 4]| {
            let n = ids.map(|id| float(env, of, id, &[]).map(f64::from).filter(|v| v.is_finite()));
            Some([n[0]?, n[1]?, n[2]?, n[3]?])
        };
        let turned = object(env, camera, d.turned, &[]);
        Some(Lens {
            rows: [numbers(whole, rows[0])?, numbers(whole, rows[1])?, numbers(whole, rows[2])?],
            turn: numbers(turned, [d.qx, d.qy, d.qz, d.qw])?,
            eye: Scene::place(env, d, object(env, camera, d.eye, &[]))?,
        })
    }

    fn place(env: &dyn Jni, d: &Ids, vec3: Obj) -> Option<[f64; 3]> {
        if vec3.is_null() || d.x.is_null() || d.y.is_null() || d.z.is_null() {
            return None;
        }
        let place = [d.x, d.y, d.z].map(|id| env.get_double_field(vec3, id));
        (!jni_failed(env) && place.iter().all(|v| v.is_finite())).then_some(place)
    }

    /// How far away they are, and what is drawn of them; None: gone, invisible, hidden, or not on the screen.
    fn suspect(&self, id: i32, style: &HighlightStyle, line: f32) -> Option<(f64, Marked)> {
        let (env, d) = (self.env, &self.d);
        let entity = object(env, self.level, d.entity, &[Arg::I(id)]);
        let at = Scene::place(env, d, object(env, entity, d.shown_at, &[Arg::F(self.part)]))?;
        let width = f64::from(float(env, entity, d.width, &[])?);
        let height = f64::from(float(env, entity, d.height, &[])?);
        let seen = mark(&self.lens, at, width, height, style, line)?;
        let to_player = [Arg::L(self.player)];
        if d.invisible_to.is_null() || env.call_boolean_method(entity, d.invisible_to, &to_player) | jni_failed(env) {
            return None;
        }
        if d.free_line.is_null() || d.what_hides.is_null() || d.no_fluid.is_null() {
            return None;
        }
        let free = |part: f64| {
            let to = [Arg::L(entity), Arg::L(d.what_hides), Arg::L(d.no_fluid), Arg::D(at[1] + height * part)];
            env.call_boolean_method(self.player, d.free_line, &to) & !jni_failed(env)
        };
        if ![0.9, 0.5, 0.05].into_iter().any(free) {
            return None;
        }
        let away: [f64; 3] = std::array::from_fn(|k| at[k] - self.lens.eye[k]);
        Some((length(&away), seen))
    }
}

#[cfg(test)]
mod tests;
