//! The highlight's shapes, with old OpenGL: boxes, the marker, their colors.

use super::super::chat_language::HighlightStyle;
use super::Cache;
use vigil_jni::jni::{Arg, Fid, Jni, Obj};
use vigil_ui::sys as gl;

pub(super) fn clamp_hitbox_line_width(thickness: i32) -> f32 {
    thickness.clamp(1, 10) as f32
}

/// The highlight's OpenGL state. Dropped, the game's is back, also when a panic ends the pass: the game would draw on
/// without textures, light and fog.
pub(super) struct DrawPass;

impl DrawPass {
    pub(super) fn begin(line_width: f32) -> DrawPass {
        gl::glPushAttrib(gl::ENABLE_BIT | gl::LINE_BIT | gl::COLOR_BUFFER_BIT | gl::DEPTH_BUFFER_BIT);
        let pass = DrawPass;
        gl::glEnable(gl::BLEND);
        gl::glBlendFunc(gl::SRC_ALPHA, gl::ONE_MINUS_SRC_ALPHA);
        gl::glLineWidth(line_width);
        gl::glDisable(gl::TEXTURE_2D);
        gl::glDisable(gl::LIGHTING);
        gl::glDisable(gl::FOG);
        gl::glEnable(gl::DEPTH_TEST);
        gl::glDepthMask(1);
        pass
    }
}

impl Drop for DrawPass {
    fn drop(&mut self) {
        gl::glPopAttrib();
    }
}

fn channel(rgb: i32, shift: i32) -> f32 {
    ((rgb >> shift) & 0xFF) as f32 / 255.0
}

fn marker_color(rgb: i32, a: f32) {
    gl::glColor4f(channel(rgb, 16), channel(rgb, 8), channel(rgb, 0), a);
}

fn marker_disc(r: f32, red: f32, green: f32, blue: f32, a: f32) {
    gl::glColor4f(red, green, blue, a);
    gl::glBegin(gl::TRIANGLE_FAN);
    gl::glVertex2f(0.0, 0.0);
    for i in 0..=32 {
        let t = std::f32::consts::TAU * i as f32 / 32.0;
        gl::glVertex2f(t.sin() * r, -t.cos() * r);
    }
    gl::glEnd();
}

fn marker_arc(r: f32, w: f32, fraction: f32) {
    let seg = ((48.0 * fraction) as i32).max(2);
    gl::glBegin(gl::TRIANGLE_STRIP);
    for i in 0..=seg {
        let t = std::f32::consts::TAU * fraction * i as f32 / seg as f32;
        let (s, c) = (t.sin(), -t.cos());
        gl::glVertex2f(s * (r - w * 0.5), c * (r - w * 0.5));
        gl::glVertex2f(s * (r + w * 0.5), c * (r + w * 0.5));
    }
    gl::glEnd();
}

fn quad2(v: [(f32, f32); 4]) {
    for (x, y) in v {
        gl::glVertex2f(x, y);
    }
}

pub(super) fn draw_marker(x: f64, y: f64, z: f64, view_yaw: f32, view_pitch: f32, s: &HighlightStyle) {
    gl::glPushMatrix();
    gl::glTranslated(x, y, z);
    gl::glRotatef(-view_yaw, 0.0, 1.0, 0.0);
    gl::glRotatef(view_pitch, 1.0, 0.0, 0.0);
    gl::glScalef(-0.025, -0.025, 0.025);
    gl::glDisable(gl::CULL_FACE);
    gl::glDepthMask(0);
    marker_disc(10.5, 0.0, 0.0, 0.0, 0.45);
    gl::glColor4f(1.0, 1.0, 1.0, 0.22);
    marker_arc(8.5, 1.6, 1.0);
    if s.confidence >= 1.0 {
        marker_color(s.ring_rgb, 0.95);
        marker_arc(8.5, 2.6, (s.confidence / 100.0).min(1.0));
    }
    if s.confirmed {
        let v = s.verdict_rgb;
        marker_disc(5.2, channel(v, 16), channel(v, 8), channel(v, 0), 1.0);
        gl::glColor4f(1.0, 1.0, 1.0, 1.0);
        gl::glLineWidth(2.0);
        gl::glBegin(gl::LINES);
        quad2([(-2.4, -2.4), (2.4, 2.4), (2.4, -2.4), (-2.4, 2.4)]);
        gl::glEnd();
    } else if s.tier >= 3 {
        marker_color(s.ring_rgb, 1.0);
        gl::glBegin(gl::TRIANGLES);
        gl::glVertex2f(0.0, -5.2);
        gl::glVertex2f(5.0, 3.8);
        gl::glVertex2f(-5.0, 3.8);
        gl::glEnd();
        gl::glColor4f(0.0, 0.0, 0.0, 0.85);
        gl::glBegin(gl::QUADS);
        quad2([(-0.7, -2.2), (0.7, -2.2), (0.7, 1.0), (-0.7, 1.0)]);
        quad2([(-0.7, 1.8), (0.7, 1.8), (0.7, 3.0), (-0.7, 3.0)]);
        gl::glEnd();
    } else if s.tier >= 1 {
        marker_color(s.ring_rgb, 1.0);
        if s.tier >= 2 {
            gl::glBegin(gl::QUADS);
            quad2([(0.0, -4.6), (4.6, 0.0), (0.0, 4.6), (-4.6, 0.0)]);
        } else {
            gl::glLineWidth(2.0);
            gl::glBegin(gl::LINE_LOOP);
            quad2([(0.0, -4.4), (4.4, 0.0), (0.0, 4.4), (-4.4, 0.0)]);
        }
        gl::glEnd();
    }
    gl::glDepthMask(1);
    gl::glPopMatrix();
}

pub(super) fn draw_filled_relative_slab(b: [f64; 6], rgb: i32, alpha: f32) {
    let [x0, y0, z0, x1, y1, z1] = b;
    gl::glColor4f(channel(rgb, 16), channel(rgb, 8), channel(rgb, 0), alpha);
    gl::glBegin(gl::QUADS);
    for (x, y, z) in [
        (x1, y0, z0),
        (x1, y1, z0),
        (x1, y1, z1),
        (x1, y0, z1),
        (x0, y0, z1),
        (x0, y1, z1),
        (x0, y1, z0),
        (x0, y0, z0),
        (x0, y1, z0),
        (x0, y1, z1),
        (x1, y1, z1),
        (x1, y1, z0),
        (x0, y0, z1),
        (x0, y0, z0),
        (x1, y0, z0),
        (x1, y0, z1),
        (x0, y0, z1),
        (x1, y0, z1),
        (x1, y1, z1),
        (x0, y1, z1),
        (x1, y0, z0),
        (x0, y0, z0),
        (x0, y1, z0),
        (x1, y1, z0),
    ] {
        gl::glVertex3d(x, y, z);
    }
    gl::glEnd();
}

fn draw_outlined_relative_aabb(env: &dyn Jni, h: &Cache, b: [f64; 6], rgb: i32, alpha: i32) {
    if h.cls_aabb.is_null()
        || h.mid_aabb_ctor.is_null()
        || h.cls_render_global.is_null()
        || h.mid_draw_outlined.is_null()
    {
        return;
    }
    let args = b.map(Arg::D);
    let aabb = env.new_object(h.cls_aabb, h.mid_aabb_ctor, &args);
    if aabb.is_null() || env.exception_check() {
        env.exception_clear();
        return;
    }
    let colour =
        [Arg::L(aabb), Arg::I((rgb >> 16) & 0xFF), Arg::I((rgb >> 8) & 0xFF), Arg::I(rgb & 0xFF), Arg::I(alpha)];
    env.call_static_void_method(h.cls_render_global, h.mid_draw_outlined, &colour);
    if env.exception_check() {
        env.exception_clear();
    }
    env.delete_local_ref(aabb);
}

pub(super) fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

fn read_axis_aligned_box(env: &dyn Jni, bb: Obj) -> Option<[f64; 6]> {
    if bb.is_null() {
        return None;
    }
    let bb_class = env.get_object_class(bb);
    if bb_class.is_null() || env.exception_check() {
        env.exception_clear();
        return None;
    }
    let fids = [c"minX", c"minY", c"minZ", c"maxX", c"maxY", c"maxZ"].map(|n| env.get_field_id(bb_class, n, c"D"));
    env.delete_local_ref(bb_class);
    if fids.iter().any(|f| f.is_null()) || env.exception_check() {
        env.exception_clear();
        return None;
    }
    let b = fids.map(|f| env.get_double_field(bb, f));
    if env.exception_check() {
        env.exception_clear();
        return None;
    }
    Some(b)
}

/// `DrawTeamColoredBoxVanilla`: whether an outline was drawn, and the box relative to the camera.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_team_colored_box_vanilla(
    env: &dyn Jni,
    h: &Cache,
    entity: Obj,
    render_manager: Obj,
    interp: [f64; 3],
    render_pos: [f64; 3],
    render: [f64; 3],
    yaw: f32,
    partial_ticks: f32,
    rgb: i32,
) -> (bool, [f64; 6]) {
    let mut b = [0.0; 6];
    let mut have_box = false;
    if !h.mid_get_entity_bb.is_null() {
        let bb = env.call_object_method(entity, h.mid_get_entity_bb, &[]);
        if !bb.is_null() && !env.exception_check() {
            if let Some(v) = read_axis_aligned_box(env, bb) {
                b = v;
                have_box = true;
            }
            env.delete_local_ref(bb);
        } else {
            env.exception_clear();
        }
    }
    let [ix, iy, iz] = interp;
    if !have_box {
        let size = |fid: Fid, fallback: f32| {
            if fid.is_null() {
                return fallback;
            }
            let v = env.get_float_field(entity, fid);
            if !env.exception_check() && v > 0.05 {
                return v;
            }
            env.exception_clear();
            fallback
        };
        let width = size(h.fid_width, 0.6);
        let height = size(h.fid_height, 1.8);
        let half_w = f64::from(width) * 0.5;
        b = [ix - half_w, iy, iz - half_w, ix + half_w, iy + f64::from(height), iz + half_w];
    } else if !h.fid_pos_x.is_null() && !h.fid_pos_y.is_null() && !h.fid_pos_z.is_null() {
        let pos_x = env.get_double_field(entity, h.fid_pos_x);
        let pos_y = env.get_double_field(entity, h.fid_pos_y);
        let pos_z = env.get_double_field(entity, h.fid_pos_z);
        if !env.exception_check() {
            let d = [ix - pos_x, iy - pos_y, iz - pos_z];
            for (i, v) in b.iter_mut().enumerate() {
                *v += d[i % 3];
            }
        } else {
            env.exception_clear();
        }
    }
    if !h.mid_get_collision_border_size.is_null() {
        let border = env.call_float_method(entity, h.mid_get_collision_border_size, &[]);
        if env.exception_check() {
            env.exception_clear();
        } else if border > 0.0 {
            let pad = f64::from(border);
            for (i, v) in b.iter_mut().enumerate() {
                *v += if i < 3 { -pad } else { pad };
            }
        }
    }
    let rel = std::array::from_fn(|i| b[i] - render_pos[i % 3]);
    if !h.cls_aabb.is_null()
        && !h.mid_aabb_ctor.is_null()
        && !h.cls_render_global.is_null()
        && !h.mid_draw_outlined.is_null()
    {
        draw_outlined_relative_aabb(env, h, rel, rgb, 255);
        return (true, rel);
    }
    if !render_manager.is_null() && !h.mid_render_debug_bb.is_null() {
        let [rx, ry, rz] = render;
        let args = [Arg::L(entity), Arg::D(rx), Arg::D(ry), Arg::D(rz), Arg::F(yaw), Arg::F(partial_ticks)];
        env.call_void_method(render_manager, h.mid_render_debug_bb, &args);
        if !env.exception_check() {
            return (true, rel);
        }
        env.exception_clear();
    }
    (false, rel)
}
