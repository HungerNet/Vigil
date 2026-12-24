//! `src/game/world_render.cpp`: the hitbox JNI cache, the suspect highlight pass (outlines through
//! RenderGlobal.drawOutlinedBoundingBox, a tinted volume and a billboard marker in legacy GL) and the
//! RenderGlobal hook (VigilRenderGlobal, installed on the client thread by VigilHitboxInstaller).
//!
//! The JNI calls follow the C++ order expression for expression, including where MSVC evaluates call
//! arguments right to left (`Lerp(GetDoubleField(last), GetDoubleField(pos), t)` reads `pos` first).
//! The GL calls are outputs that are not on the tape.

mod draw;
mod hook;
mod lookup;

use super::chat_language::HighlightStyle;
use crate::game::failure;
use draw::{
    DrawPass, clamp_hitbox_line_width, draw_filled_relative_slab, draw_marker, draw_team_colored_box_vanilla, lerp,
};
pub use hook::{
    HookNatives, after_render_entities, install_render_global, is_render_global_hook_installed, set_hook_natives,
    try_install_render_global_hook,
};
pub use lookup::{hitbox_jni_ready, try_resolve_hitbox_jni};
use std::ffi::CStr;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use vigil_jni::jni::{Arg, Fid, Jni, Mid, Obj};
use vigil_ui::sys as gl;

const WORLD: &CStr = c"Lnet/minecraft/world/World;";

const WORLD_CLIENT: &CStr = c"Lnet/minecraft/client/multiplayer/WorldClient;";

const AABB: &CStr = c"()Lnet/minecraft/util/AxisAlignedBB;";

const DRAW_OUTLINED: &CStr = c"(Lnet/minecraft/util/AxisAlignedBB;IIII)V";

const RENDER_GLOBAL: &CStr = c"Lnet/minecraft/client/renderer/RenderGlobal;";

const COPY_SIG: &CStr = c"(Lnet/minecraft/client/renderer/RenderGlobal;Lnet/minecraft/client/renderer/RenderGlobal;)V";

const LOAD_CLASS: &CStr = c"(Ljava/lang/String;)Ljava/lang/Class;";

/// `HitboxJniCache`.
#[derive(Clone, Copy, Debug, Default)]
struct Cache {
    resolved: bool,
    ok: bool,
    mid_get_render_manager: Mid,
    mid_get_entity_bb: Mid,
    mid_get_collision_border_size: Mid,
    mid_entity_is_invisible: Mid,
    mid_entity_is_invisible_to_player: Mid,
    mid_render_debug_bb: Mid,
    mid_aabb_ctor: Mid,
    mid_draw_outlined: Mid,
    mid_list_size: Mid,
    mid_list_get: Mid,
    cls_aabb: Obj,
    cls_render_global: Obj,
    cls_entity_player: Obj,
    mid_get_health: Mid,
    mid_get_max_health: Mid,
    fid_timer: Fid,
    fid_partial_ticks: Fid,
    fid_world: Fid,
    fid_rm_world_obj: Fid,
    fid_entity_world_obj: Fid,
    fid_world_player_list: Fid,
    fid_world_entity_list: Fid,
    fid_self: Fid,
    fid_rm_viewer_x: Fid,
    fid_rm_viewer_y: Fid,
    fid_rm_viewer_z: Fid,
    fid_rm_view_yaw: Fid,
    fid_rm_view_pitch: Fid,
    fid_pos_x: Fid,
    fid_pos_y: Fid,
    fid_pos_z: Fid,
    fid_last_x: Fid,
    fid_last_y: Fid,
    fid_last_z: Fid,
    fid_yaw: Fid,
    fid_pitch: Fid,
    fid_width: Fid,
    fid_height: Fid,
    fid_eid: Fid,
    fid_display_w: Fid,
    fid_display_h: Fid,
    use_entity_camera: bool,
}

/// The file's statics (`g_hitbox`, the flags and the hook class globals).
#[derive(Debug, Default)]
struct State {
    cache: Cache,
    last_try_at: u64,
    last_log: u64,
    logged_ok: bool,
    install_scheduled: bool,
    hook_classes_ready: bool,
    hook_class: Obj,
    installer_class: Obj,
    hook_installed: bool,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Mutex::default);

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The runtime's restart (D11): the world pass's bindings are resolved again (the hook classes and the
/// installed hook stay), at once.
pub fn drop_bindings() {
    let mut st = state();
    st.cache = Cache::default();
    st.last_try_at = 0;
}

/// `HighlightQuery`: the style for an entity id, or false to skip it.
pub type HighlightQuery<'a> = dyn FnMut(i32, &mut HighlightStyle) -> bool + 'a;

/// `RenderSuspectHighlights`. `thickness` is the `highlight.thickness` setting.
pub fn render_suspect_highlights(env: &dyn Jni, mc: Obj, thickness: f64, query: &mut HighlightQuery<'_>) {
    if mc.is_null() {
        return;
    }
    if !state().cache.ok {
        try_resolve_hitbox_jni(env, mc);
        if !state().cache.ok {
            return;
        }
    }
    let h = state().cache;
    let render_manager = env.call_object_method(mc, h.mid_get_render_manager, &[]);
    if render_manager.is_null() || env.exception_check() {
        env.exception_clear();
        return;
    }
    let timer = env.get_object_field(mc, h.fid_timer);
    if timer.is_null() || env.exception_check() {
        env.exception_clear();
        env.delete_local_ref(render_manager);
        return;
    }
    let partial_ticks = env.get_float_field(timer, h.fid_partial_ticks);
    env.delete_local_ref(timer);
    let mut self_ = env.get_object_field(mc, h.fid_self);
    if env.exception_check() {
        env.exception_clear();
        self_ = Obj::NULL;
    }
    let mut viewer = [0.0; 3];
    if !h.use_entity_camera {
        viewer =
            [h.fid_rm_viewer_x, h.fid_rm_viewer_y, h.fid_rm_viewer_z].map(|f| env.get_double_field(render_manager, f));
    } else if !self_.is_null() {
        let t = f64::from(partial_ticks);
        // MSVC evaluates Lerp's arguments right to left: the current position, then the last.
        for (i, (last, pos)) in [(h.fid_last_x, h.fid_pos_x), (h.fid_last_y, h.fid_pos_y), (h.fid_last_z, h.fid_pos_z)]
            .into_iter()
            .enumerate()
        {
            let p = env.get_double_field(self_, pos);
            viewer[i] = lerp(env.get_double_field(self_, last), p, t);
        }
    }
    let [vx, vy, vz] = viewer;
    if env.exception_check() {
        env.exception_clear();
        if !self_.is_null() {
            env.delete_local_ref(self_);
        }
        env.delete_local_ref(render_manager);
        return;
    }
    let mut world = if h.fid_world.is_null() { Obj::NULL } else { env.get_object_field(mc, h.fid_world) };
    if env.exception_check() {
        env.exception_clear();
        world = Obj::NULL;
    }
    let mut player_list = if !world.is_null() && !h.fid_world_player_list.is_null() {
        env.get_object_field(world, h.fid_world_player_list)
    } else {
        Obj::NULL
    };
    if env.exception_check() {
        env.exception_clear();
        player_list = Obj::NULL;
    }
    if !world.is_null() {
        env.delete_local_ref(world);
    }
    if player_list.is_null() {
        if !self_.is_null() {
            env.delete_local_ref(self_);
        }
        env.delete_local_ref(render_manager);
        return;
    }
    let count = env.call_int_method(player_list, h.mid_list_size, &[]);
    if env.exception_check() {
        env.exception_clear();
    }
    let mut pass = None;
    for i in 0..count {
        let entity = env.call_object_method(player_list, h.mid_list_get, &[Arg::I(i)]);
        if entity.is_null() || env.exception_check() {
            env.exception_clear();
            continue;
        }
        if !self_.is_null() && env.is_same_object(entity, self_) {
            env.delete_local_ref(entity);
            continue;
        }
        let entity_id = if h.fid_eid.is_null() { -1 } else { env.get_int_field(entity, h.fid_eid) };
        let mut style = HighlightStyle::default();
        if entity_id < 0 || !query(entity_id, &mut style) {
            env.delete_local_ref(entity);
            continue;
        }
        let rgb = style.rgb;
        let fill = style.fill_alpha;
        let pos = [h.fid_pos_x, h.fid_pos_y, h.fid_pos_z].map(|f| env.get_double_field(entity, f));
        let last = [h.fid_last_x, h.fid_last_y, h.fid_last_z].map(|f| env.get_double_field(entity, f));
        let yaw = env.get_float_field(entity, h.fid_yaw);
        if env.exception_check() {
            env.exception_clear();
            env.delete_local_ref(entity);
            continue;
        }
        let t = f64::from(partial_ticks);
        let interp: [f64; 3] = std::array::from_fn(|k| lerp(last[k], pos[k], t));
        let [ix, iy, iz] = interp;
        if pass.is_none() {
            pass = Some(DrawPass::begin(clamp_hitbox_line_width(thickness as i32)));
        }
        let render = [ix - vx, iy - vy, iz - vz];
        let (drawn, r) = draw_team_colored_box_vanilla(
            env,
            &h,
            entity,
            render_manager,
            interp,
            viewer,
            render,
            yaw,
            partial_ticks,
            rgb,
        );
        failure::plant_inside(failure::entry::RENDER_ENTITIES);
        if drawn && fill > 0.0 {
            gl::glDepthMask(0);
            draw_filled_relative_slab(r, rgb, fill);
            gl::glDepthMask(1);
        }
        if style.marker
            && (style.tier > 0 || style.confirmed)
            && !h.fid_rm_view_yaw.is_null()
            && !h.fid_rm_view_pitch.is_null()
        {
            let view_pitch = env.get_float_field(render_manager, h.fid_rm_view_yaw);
            let view_yaw = env.get_float_field(render_manager, h.fid_rm_view_pitch);
            if !env.exception_check() {
                let top = if drawn { r[4] } else { iy + 1.9 - vy };
                let x = if drawn { (r[0] + r[3]) * 0.5 } else { ix - vx };
                let z = if drawn { (r[2] + r[5]) * 0.5 } else { iz - vz };
                draw_marker(x, top + 0.55, z, view_yaw, view_pitch, &style);
            } else {
                env.exception_clear();
            }
        }
        env.delete_local_ref(entity);
    }
    drop(pass);
    if !self_.is_null() {
        env.delete_local_ref(self_);
    }
    env.delete_local_ref(player_list);
    env.delete_local_ref(render_manager);
}
