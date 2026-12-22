//! `src/game/world_render.cpp`: the hitbox JNI cache, the suspect highlight pass (outlines through
//! RenderGlobal.drawOutlinedBoundingBox, a tinted volume and a billboard marker in legacy GL) and the
//! RenderGlobal hook (VigilRenderGlobal, installed on the client thread by VigilHitboxInstaller).
//!
//! The JNI calls follow the C++ order expression for expression, including where MSVC evaluates call
//! arguments right to left (`Lerp(GetDoubleField(last), GetDoubleField(pos), t)` reads `pos` first).
//! The GL calls are outputs that are not on the tape.

use super::bytecode::{VIGIL_HITBOX_INSTALLER, VIGIL_RENDER_GLOBAL};
use super::chat_language::HighlightStyle;
use super::class_finder::find_class;
use super::jvm::globals;
use super::mc::{resolve_field, resolve_field_flex, resolve_instance_method, resolve_static_method};
use crate::{clock, log};
use std::ffi::CStr;
use std::sync::{LazyLock, Mutex, MutexGuard, OnceLock, PoisonError};
use vigil_jni::jni::{Arg, Fid, Jni, Mid, Native, Obj};
use vigil_jni::tape::Value;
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
/// installed hook stay).
pub fn drop_bindings() {
    state().cache = Cache::default();
}

/// The native entry points the hook classes bind (`Java_VigilRenderGlobal_nativeAfterRenderEntities`,
/// `Java_VigilHitboxInstaller_nativeInstallRenderGlobal`), as function addresses. The runtime's
/// entries (src/sys) set them; they wrap [`after_render_entities`] and [`install_render_global`].
#[derive(Clone, Copy, Debug)]
pub struct HookNatives {
    pub after_render_entities: usize,
    pub install_render_global: usize,
}

static NATIVES: OnceLock<HookNatives> = OnceLock::new();

/// Sets the hook natives (once; later calls are ignored).
pub fn set_hook_natives(natives: HookNatives) {
    let _ = NATIVES.set(natives);
}

fn clamp_hitbox_line_width(thickness: i32) -> f32 {
    thickness.clamp(1, 10) as f32
}

fn hitbox_begin_draw_pass(line_width: f32) {
    gl::glPushAttrib(gl::ENABLE_BIT | gl::LINE_BIT | gl::COLOR_BUFFER_BIT | gl::DEPTH_BUFFER_BIT);
    gl::glEnable(gl::BLEND);
    gl::glBlendFunc(gl::SRC_ALPHA, gl::ONE_MINUS_SRC_ALPHA);
    gl::glLineWidth(line_width);
    gl::glDisable(gl::TEXTURE_2D);
    gl::glDisable(gl::LIGHTING);
    gl::glDisable(gl::FOG);
    gl::glEnable(gl::DEPTH_TEST);
    gl::glDepthMask(1);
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

fn draw_marker(x: f64, y: f64, z: f64, view_yaw: f32, view_pitch: f32, s: &HighlightStyle) {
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

fn draw_filled_relative_slab(b: [f64; 6], rgb: i32, alpha: f32) {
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

/// `ResolveEntityFloatField`: the legacy, then the primary obfuscated name, then the MCP one.
fn resolve_entity_float_field(env: &dyn Jni, cls: Obj, mcp: &CStr, obf_primary: &CStr, obf_legacy: &CStr) -> Fid {
    if cls.is_null() {
        return Fid::NULL;
    }
    for name in [obf_legacy, obf_primary, mcp] {
        let fid = env.get_field_id(cls, name, c"F");
        if !fid.is_null() && !env.exception_check() {
            return fid;
        }
        env.exception_clear();
    }
    Fid::NULL
}

fn resolve_entity_bounding_box_method(env: &dyn Jni, cls: Obj) -> Mid {
    if cls.is_null() {
        return Mid::NULL;
    }
    for name in [c"S", c"aR", c"getEntityBoundingBox", c"getCollisionBoundingBox"] {
        let mid = env.get_method_id(cls, name, AABB);
        if !mid.is_null() && !env.exception_check() {
            return mid;
        }
        env.exception_clear();
    }
    Mid::NULL
}

fn resolve_draw_outlined_method(env: &dyn Jni, rg_class: Obj) -> Mid {
    if rg_class.is_null() {
        return Mid::NULL;
    }
    let mid = resolve_static_method(env, rg_class, DRAW_OUTLINED, None, Some(c"a"));
    if !mid.is_null() {
        return mid;
    }
    resolve_static_method(env, rg_class, DRAW_OUTLINED, Some(c"drawOutlinedBoundingBox"), Some(c"a"))
}

/// `LoadInjectedClass`: DefineClass, else the loader's loadClass.
fn load_injected_class(env: &dyn Jni, loader: Obj, name: &CStr, bytes: &[u8]) -> Obj {
    let mut cls = if loader.is_null() { Obj::NULL } else { env.define_class(name, loader, bytes) };
    if env.exception_check() || cls.is_null() {
        env.exception_clear();
        if !loader.is_null() {
            let loader_class = env.get_object_class(loader);
            let mid_load = if loader_class.is_null() {
                Mid::NULL
            } else {
                env.get_method_id(loader_class, c"loadClass", LOAD_CLASS)
            };
            if !loader_class.is_null() {
                env.delete_local_ref(loader_class);
            }
            if !mid_load.is_null() {
                let jname = env.new_string_utf(name.to_bytes());
                cls = env.call_object_method(loader, mid_load, &[Arg::L(jname)]);
                env.delete_local_ref(jname);
                if env.exception_check() {
                    env.exception_clear();
                    cls = Obj::NULL;
                }
            }
        }
    }
    cls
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

/// `LoadClassViaMc`: the class through Minecraft's class loader (a local reference), or null.
fn load_class_via_mc(env: &dyn Jni, mc: Obj, binary_name: &CStr) -> Obj {
    if mc.is_null() {
        return Obj::NULL;
    }
    let obj_class = env.find_class(c"java/lang/Object");
    let class_class = env.find_class(c"java/lang/Class");
    let loader_class = env.find_class(c"java/lang/ClassLoader");
    if obj_class.is_null() || class_class.is_null() || loader_class.is_null() || env.exception_check() {
        env.exception_clear();
        return Obj::NULL;
    }
    let mid_get_class = env.get_method_id(obj_class, c"getClass", c"()Ljava/lang/Class;");
    let mid_get_loader = env.get_method_id(class_class, c"getClassLoader", c"()Ljava/lang/ClassLoader;");
    let mid_load_class = env.get_method_id(loader_class, c"loadClass", LOAD_CLASS);
    env.delete_local_ref(obj_class);
    env.delete_local_ref(class_class);
    env.delete_local_ref(loader_class);
    if mid_get_class.is_null() || mid_get_loader.is_null() || mid_load_class.is_null() || env.exception_check() {
        env.exception_clear();
        return Obj::NULL;
    }
    let mc_class_obj = env.call_object_method(mc, mid_get_class, &[]);
    if mc_class_obj.is_null() || env.exception_check() {
        env.exception_clear();
        return Obj::NULL;
    }
    let loader = env.call_object_method(mc_class_obj, mid_get_loader, &[]);
    env.delete_local_ref(mc_class_obj);
    if loader.is_null() || env.exception_check() {
        env.exception_clear();
        return Obj::NULL;
    }
    let jname = env.new_string_utf(binary_name.to_bytes());
    let loaded = env.call_object_method(loader, mid_load_class, &[Arg::L(jname)]);
    env.delete_local_ref(jname);
    env.delete_local_ref(loader);
    if loaded.is_null() || env.exception_check() {
        env.exception_clear();
        return Obj::NULL;
    }
    loaded
}

fn load_hitbox_entity_class(env: &dyn Jni, mc: Obj, obf_name: &CStr, mcp_slash: &CStr) -> Obj {
    let lunar = find_class(env, mcp_slash);
    if !lunar.is_null() && !env.exception_check() {
        return lunar;
    }
    env.exception_clear();
    let mut cls = load_class_via_mc(env, mc, obf_name);
    if cls.is_null() {
        cls = env.find_class(obf_name);
    }
    if !cls.is_null() && env.exception_check() {
        env.exception_clear();
        return Obj::NULL;
    }
    cls
}

fn resolve_entity_is_invisible_to_player(env: &dyn Jni, entity_class: Obj) -> Mid {
    if entity_class.is_null() {
        return Mid::NULL;
    }
    const PLAYER: &CStr = c"(Lnet/minecraft/entity/player/EntityPlayer;)Z";
    for (name, sig) in [
        (c"isInvisibleToPlayer", PLAYER),
        (c"f", PLAYER),
        (c"isInvisibleToPlayer", PLAYER),
        (c"f", PLAYER),
        (c"f", c"(Lnet/minecraft/client/entity/EntityPlayerSP;)Z"),
        (c"f", c"(Lnet/minecraft/client/entity/EntityOtherPlayerMP;)Z"),
    ] {
        let mid = env.get_method_id(entity_class, name, sig);
        if !mid.is_null() && !env.exception_check() {
            return mid;
        }
        env.exception_clear();
    }
    Mid::NULL
}

fn resolve_entity_invisible_methods(env: &dyn Jni, h: &mut Cache, mc: Obj, entity_class: Obj) {
    let mut pk = load_hitbox_entity_class(env, mc, c"pk", c"net/minecraft/entity/Entity");
    if pk.is_null() && !entity_class.is_null() {
        pk = entity_class;
    }
    if pk.is_null() {
        return;
    }
    if h.mid_entity_is_invisible.is_null() {
        h.mid_entity_is_invisible = resolve_instance_method(env, pk, c"()Z", Some(c"isInvisible"), Some(c"ax"));
        if env.exception_check() {
            env.exception_clear();
            h.mid_entity_is_invisible = Mid::NULL;
        }
    }
    if h.mid_entity_is_invisible_to_player.is_null() {
        h.mid_entity_is_invisible_to_player = resolve_entity_is_invisible_to_player(env, pk);
    }
    if pk != entity_class {
        env.delete_local_ref(pk);
    }
}

fn resolve_rm_fields_from_class(env: &dyn Jni, h: &mut Cache, rm_class: Obj) {
    if rm_class.is_null() {
        return;
    }
    for [x, y, z] in [[c"o", c"p", c"q"], [c"h", c"i", c"j"]] {
        let fx = env.get_field_id(rm_class, x, c"D");
        let fy = env.get_field_id(rm_class, y, c"D");
        let fz = env.get_field_id(rm_class, z, c"D");
        if !fx.is_null() && !fy.is_null() && !fz.is_null() && !env.exception_check() {
            h.fid_rm_viewer_x = fx;
            h.fid_rm_viewer_y = fy;
            h.fid_rm_viewer_z = fz;
            break;
        }
        env.exception_clear();
    }
    h.fid_rm_view_yaw = env.get_field_id(rm_class, c"playerViewX", c"F");
    if h.fid_rm_view_yaw.is_null() || env.exception_check() {
        env.exception_clear();
        h.fid_rm_view_yaw = Fid::NULL;
    }
    h.fid_rm_view_pitch = env.get_field_id(rm_class, c"playerViewY", c"F");
    if h.fid_rm_view_pitch.is_null() || env.exception_check() {
        env.exception_clear();
        h.fid_rm_view_pitch = Fid::NULL;
    }
    if h.fid_rm_world_obj.is_null() {
        h.fid_rm_world_obj = resolve_field_flex(env, rm_class, Some(c"worldObj"), Some(c"b"), &[WORLD, WORLD]);
    }
    h.mid_render_debug_bb =
        env.get_method_id(rm_class, c"renderDebugBoundingBox", c"(Lnet/minecraft/entity/Entity;DDDFF)V");
    if h.mid_render_debug_bb.is_null() || env.exception_check() {
        env.exception_clear();
        h.mid_render_debug_bb = Mid::NULL;
    }
}

fn resolve_aabb_class(env: &dyn Jni, h: &mut Cache, mc: Obj) -> bool {
    let mut aabb_class = load_class_via_mc(env, mc, c"net.minecraft.util.AxisAlignedBB");
    if aabb_class.is_null() {
        aabb_class = find_class(env, c"net/minecraft/util/AxisAlignedBB");
    }
    if aabb_class.is_null() || env.exception_check() {
        env.exception_clear();
        return false;
    }
    let ctor = env.get_method_id(aabb_class, c"<init>", c"(DDDDDD)V");
    if ctor.is_null() || env.exception_check() {
        env.exception_clear();
        env.delete_local_ref(aabb_class);
        return false;
    }
    h.mid_aabb_ctor = ctor;
    h.cls_aabb = env.new_global_ref(aabb_class);
    env.delete_local_ref(aabb_class);
    !h.cls_aabb.is_null()
}

fn clear_hitbox_global_refs(env: &dyn Jni, h: &mut Cache) {
    for cls in [&mut h.cls_aabb, &mut h.cls_render_global, &mut h.cls_entity_player] {
        if !cls.is_null() {
            env.delete_global_ref(*cls);
            *cls = Obj::NULL;
        }
    }
    h.mid_get_health = Mid::NULL;
    h.mid_get_max_health = Mid::NULL;
}

/// The entity fields both resolution passes read (posX .. entityId, the bounding box method).
fn resolve_entity_fields(env: &dyn Jni, h: &mut Cache, cls: Obj) {
    h.fid_pos_x = env.get_field_id(cls, c"posX", c"D");
    h.fid_pos_y = env.get_field_id(cls, c"posY", c"D");
    h.fid_pos_z = env.get_field_id(cls, c"posZ", c"D");
    h.fid_last_x = env.get_field_id(cls, c"lastTickPosX", c"D");
    h.fid_last_y = env.get_field_id(cls, c"lastTickPosY", c"D");
    h.fid_last_z = env.get_field_id(cls, c"lastTickPosZ", c"D");
    h.fid_yaw = env.get_field_id(cls, c"rotationYaw", c"F");
    h.fid_pitch = env.get_field_id(cls, c"rotationPitch", c"F");
    h.fid_width = resolve_entity_float_field(env, cls, c"width", c"J", c"l");
    h.fid_height = resolve_entity_float_field(env, cls, c"height", c"K", c"m");
    h.fid_eid = env.get_field_id(cls, c"entityId", c"I");
    h.mid_get_entity_bb = resolve_entity_bounding_box_method(env, cls);
}

/// The body of `TryResolveHitboxJni` after the cache reset; false where the C++ returns early.
fn resolve_hitbox(env: &dyn Jni, h: &mut Cache, mc: Obj) -> bool {
    let mc_class = env.get_object_class(mc);
    if mc_class.is_null() || env.exception_check() {
        env.exception_clear();
        return false;
    }
    h.mid_get_render_manager =
        env.get_method_id(mc_class, c"getRenderManager", c"()Lnet/minecraft/client/renderer/entity/RenderManager;");
    if h.mid_get_render_manager.is_null() || env.exception_check() {
        env.exception_clear();
        h.mid_get_render_manager = Mid::NULL;
    }
    h.fid_timer = env.get_field_id(mc_class, c"timer", c"Lnet/minecraft/util/Timer;");
    if !h.fid_timer.is_null() && !env.exception_check() {
        let timer = env.get_object_field(mc, h.fid_timer);
        if !timer.is_null() && !env.exception_check() {
            let timer_class = env.get_object_class(timer);
            if !timer_class.is_null() && !env.exception_check() {
                h.fid_partial_ticks = env.get_field_id(timer_class, c"renderPartialTicks", c"F");
                if env.exception_check() {
                    env.exception_clear();
                    h.fid_partial_ticks = Fid::NULL;
                }
                env.delete_local_ref(timer_class);
            } else {
                env.exception_clear();
            }
            env.delete_local_ref(timer);
        } else {
            env.exception_clear();
        }
    } else {
        env.exception_clear();
        h.fid_timer = Fid::NULL;
    }
    let mut render_manager = Obj::NULL;
    if !h.mid_get_render_manager.is_null() {
        render_manager = env.call_object_method(mc, h.mid_get_render_manager, &[]);
        if env.exception_check() {
            env.exception_clear();
            render_manager = Obj::NULL;
        }
    }
    let mut rm_class = Obj::NULL;
    if !render_manager.is_null() {
        rm_class = env.get_object_class(render_manager);
        if env.exception_check() {
            env.exception_clear();
            rm_class = Obj::NULL;
        }
    }
    if rm_class.is_null() {
        rm_class = load_class_via_mc(env, mc, c"net.minecraft.client.renderer.entity.RenderManager");
        if rm_class.is_null() {
            rm_class = find_class(env, c"net/minecraft/client/renderer/entity/RenderManager");
        }
        if env.exception_check() {
            env.exception_clear();
            rm_class = Obj::NULL;
        }
    }
    if !rm_class.is_null() {
        resolve_rm_fields_from_class(env, h, rm_class);
        env.delete_local_ref(rm_class);
    }
    h.fid_world =
        resolve_field_flex(env, mc_class, Some(c"theWorld"), Some(c"f"), &[WORLD_CLIENT, WORLD, WORLD_CLIENT, WORLD]);
    h.fid_self = env.get_field_id(mc_class, c"thePlayer", c"Lnet/minecraft/client/entity/EntityPlayerSP;");
    if env.exception_check() {
        env.exception_clear();
        h.fid_self = Fid::NULL;
    }
    h.fid_display_w = env.get_field_id(mc_class, c"displayWidth", c"I");
    h.fid_display_h = env.get_field_id(mc_class, c"displayHeight", c"I");
    if env.exception_check() {
        env.exception_clear();
    }
    let mut self_ = if h.fid_self.is_null() { Obj::NULL } else { env.get_object_field(mc, h.fid_self) };
    if env.exception_check() {
        env.exception_clear();
        self_ = Obj::NULL;
    }
    let mut entity_base = load_class_via_mc(env, mc, c"net.minecraft.entity.Entity");
    if entity_base.is_null() {
        entity_base = find_class(env, c"net/minecraft/entity/Entity");
    }
    if !entity_base.is_null() && !env.exception_check() {
        h.fid_entity_world_obj = resolve_field_flex(env, entity_base, Some(c"worldObj"), Some(c"o"), &[WORLD, WORLD]);
        env.delete_local_ref(entity_base);
    } else {
        env.exception_clear();
    }
    let mut world = Obj::NULL;
    let read_world = |owner: Obj, fid: Fid| {
        let w = env.get_object_field(owner, fid);
        if env.exception_check() {
            env.exception_clear();
            return Obj::NULL;
        }
        w
    };
    if !h.fid_world.is_null() {
        world = read_world(mc, h.fid_world);
    }
    if world.is_null() && !h.fid_rm_world_obj.is_null() && !render_manager.is_null() {
        world = read_world(render_manager, h.fid_rm_world_obj);
    }
    if world.is_null() && !h.fid_entity_world_obj.is_null() && !self_.is_null() {
        world = read_world(self_, h.fid_entity_world_obj);
    }
    if !world.is_null() {
        let world_class = env.get_object_class(world);
        if !world_class.is_null() && !env.exception_check() {
            const LIST: &CStr = c"Ljava/util/List;";
            h.fid_world_player_list = resolve_field(env, world_class, LIST, Some(c"playerEntities"), Some(c"j"));
            if env.exception_check() {
                env.exception_clear();
                h.fid_world_player_list = Fid::NULL;
            }
            h.fid_world_entity_list = resolve_field(env, world_class, LIST, Some(c"loadedEntityList"), Some(c"f"));
            if env.exception_check() {
                env.exception_clear();
                h.fid_world_entity_list = Fid::NULL;
            }
            env.delete_local_ref(world_class);
        } else {
            env.exception_clear();
        }
        env.delete_local_ref(world);
    }
    let mut probe = self_;
    let mut player_list = Obj::NULL;
    if probe.is_null() {
        let fid_list = h.fid_world_player_list;
        let mut w2 = if h.fid_world.is_null() { Obj::NULL } else { env.get_object_field(mc, h.fid_world) };
        if env.exception_check() {
            env.exception_clear();
            w2 = Obj::NULL;
        }
        if !w2.is_null() && !fid_list.is_null() {
            player_list = env.get_object_field(w2, fid_list);
            if env.exception_check() {
                env.exception_clear();
                player_list = Obj::NULL;
            }
        }
        if !w2.is_null() {
            env.delete_local_ref(w2);
        }
        if !player_list.is_null() {
            let list_class = env.get_object_class(player_list);
            let (mid_size, mid_get) = if list_class.is_null() {
                (Mid::NULL, Mid::NULL)
            } else {
                let size = env.get_method_id(list_class, c"size", c"()I");
                (size, env.get_method_id(list_class, c"get", c"(I)Ljava/lang/Object;"))
            };
            if !list_class.is_null() {
                env.delete_local_ref(list_class);
            }
            if !mid_size.is_null() && !mid_get.is_null() && !env.exception_check() {
                let n = env.call_int_method(player_list, mid_size, &[]);
                if !env.exception_check() && n > 0 {
                    probe = env.call_object_method(player_list, mid_get, &[Arg::I(0)]);
                    if env.exception_check() {
                        env.exception_clear();
                        probe = Obj::NULL;
                    }
                } else {
                    env.exception_clear();
                }
            } else {
                env.exception_clear();
            }
        }
    }
    if probe.is_null() && !self_.is_null() {
        probe = self_;
    }
    if h.fid_pos_x.is_null() {
        let mut pk = load_class_via_mc(env, mc, c"net.minecraft.entity.Entity");
        if pk.is_null() {
            pk = find_class(env, c"net/minecraft/entity/Entity");
        }
        if !pk.is_null() && !env.exception_check() {
            resolve_entity_fields(env, h, pk);
            h.mid_get_collision_border_size =
                resolve_instance_method(env, pk, c"()F", Some(c"getCollisionBorderSize"), Some(c"ao"));
            if env.exception_check() {
                env.exception_clear();
            }
            resolve_entity_invisible_methods(env, h, mc, pk);
            env.delete_local_ref(pk);
        } else {
            env.exception_clear();
        }
    }
    if !probe.is_null() {
        let entity_class = env.get_object_class(probe);
        if !entity_class.is_null() && !env.exception_check() {
            resolve_entity_fields(env, h, entity_class);
            if env.exception_check() {
                env.exception_clear();
                h.mid_get_entity_bb = Mid::NULL;
            }
            if h.mid_get_collision_border_size.is_null() {
                h.mid_get_collision_border_size =
                    resolve_instance_method(env, entity_class, c"()F", Some(c"getCollisionBorderSize"), Some(c"ao"));
                if env.exception_check() {
                    env.exception_clear();
                    h.mid_get_collision_border_size = Mid::NULL;
                }
            }
            resolve_entity_invisible_methods(env, h, mc, entity_class);
            env.delete_local_ref(entity_class);
        } else {
            env.exception_clear();
        }
    } else {
        resolve_entity_invisible_methods(env, h, mc, Obj::NULL);
    }
    let fid_render_global = env.get_field_id(mc_class, c"renderGlobal", RENDER_GLOBAL);
    if !fid_render_global.is_null() && !env.exception_check() {
        let rg = env.get_object_field(mc, fid_render_global);
        if !rg.is_null() && !env.exception_check() {
            let rg_class = env.get_object_class(rg);
            if !rg_class.is_null() && !env.exception_check() {
                h.mid_draw_outlined = resolve_draw_outlined_method(env, rg_class);
                if !h.mid_draw_outlined.is_null() && !env.exception_check() {
                    h.cls_render_global = env.new_global_ref(rg_class);
                } else {
                    env.exception_clear();
                    h.mid_draw_outlined = Mid::NULL;
                }
                env.delete_local_ref(rg_class);
            } else {
                env.exception_clear();
            }
            env.delete_local_ref(rg);
        } else {
            env.exception_clear();
        }
    } else {
        env.exception_clear();
    }
    if h.cls_aabb.is_null() {
        resolve_aabb_class(env, h, mc);
    }
    let mut player_class = load_class_via_mc(env, mc, c"net.minecraft.client.entity.AbstractClientPlayer");
    if player_class.is_null() {
        player_class = find_class(env, c"net/minecraft/client/entity/AbstractClientPlayer");
    }
    if player_class.is_null() || env.exception_check() {
        env.exception_clear();
        player_class = load_class_via_mc(env, mc, c"net.minecraft.client.entity.EntityOtherPlayerMP");
        if player_class.is_null() {
            player_class = find_class(env, c"net/minecraft/client/entity/EntityOtherPlayerMP");
        }
    }
    if !player_class.is_null() && !env.exception_check() {
        h.cls_entity_player = env.new_global_ref(player_class);
        env.delete_local_ref(player_class);
    } else {
        env.exception_clear();
    }
    let living = load_hitbox_entity_class(env, mc, c"pr", c"net/minecraft/entity/EntityLivingBase");
    if !living.is_null() && !env.exception_check() {
        let method = |mcp: &CStr, obf: &CStr| {
            let mid = env.get_method_id(living, mcp, c"()F");
            if !mid.is_null() && !env.exception_check() {
                return mid;
            }
            env.exception_clear();
            let mid = env.get_method_id(living, obf, c"()F");
            if mid.is_null() || env.exception_check() {
                env.exception_clear();
                return Mid::NULL;
            }
            mid
        };
        h.mid_get_health = method(c"getHealth", c"bn");
        h.mid_get_max_health = method(c"getMaxHealth", c"bu");
        env.delete_local_ref(living);
    } else {
        env.exception_clear();
    }
    let list_class = env.find_class(c"java/util/List");
    if !list_class.is_null() && !env.exception_check() {
        h.mid_list_size = env.get_method_id(list_class, c"size", c"()I");
        h.mid_list_get = env.get_method_id(list_class, c"get", c"(I)Ljava/lang/Object;");
        env.delete_local_ref(list_class);
    } else {
        env.exception_clear();
    }
    if !self_.is_null() {
        env.delete_local_ref(self_);
    }
    if !probe.is_null() && probe != self_ {
        env.delete_local_ref(probe);
    }
    if !player_list.is_null() {
        env.delete_local_ref(player_list);
    }
    if !render_manager.is_null() {
        env.delete_local_ref(render_manager);
    }
    env.delete_local_ref(mc_class);
    if env.exception_check() {
        env.exception_clear();
    }
    true
}

fn hitbox_ok(h: &Cache) -> (bool, bool) {
    let has_world_source = !h.fid_world.is_null() || !h.fid_rm_world_obj.is_null() || !h.fid_entity_world_obj.is_null();
    let has_entity_list = !h.fid_world_player_list.is_null() || !h.fid_world_entity_list.is_null();
    let has_rm_camera =
        [h.fid_rm_viewer_x, h.fid_rm_viewer_y, h.fid_rm_viewer_z, h.fid_rm_view_yaw, h.fid_rm_view_pitch]
            .iter()
            .all(|f| !f.is_null());
    let use_entity_camera =
        !has_rm_camera && [h.fid_self, h.fid_pos_x, h.fid_last_x, h.fid_yaw, h.fid_pitch].iter().all(|f| !f.is_null());
    let fids = [
        h.fid_timer,
        h.fid_partial_ticks,
        h.fid_self,
        h.fid_pos_x,
        h.fid_pos_y,
        h.fid_pos_z,
        h.fid_last_x,
        h.fid_last_y,
        h.fid_last_z,
        h.fid_yaw,
        h.fid_eid,
        h.fid_display_w,
        h.fid_display_h,
    ];
    let mids = [
        h.mid_get_render_manager,
        h.mid_get_entity_bb,
        h.mid_aabb_ctor,
        h.mid_draw_outlined,
        h.mid_list_size,
        h.mid_list_get,
    ];
    let ok = (has_rm_camera || use_entity_camera)
        && has_world_source
        && has_entity_list
        && fids.iter().all(|f| !f.is_null())
        && mids.iter().all(|m| !m.is_null())
        && [h.cls_aabb, h.cls_render_global, h.cls_entity_player].iter().all(|c| !c.is_null());
    (ok, use_entity_camera)
}

/// `TryResolveHitboxJni`: resolves the cache (at most every 2 s until it succeeds).
pub fn try_resolve_hitbox_jni(env: &dyn Jni, mc: Obj) -> bool {
    if state().cache.ok {
        return true;
    }
    let now = clock::tick_count64();
    {
        let mut st = state();
        if st.last_try_at != 0 && now.wrapping_sub(st.last_try_at) < 2000 {
            return false;
        }
        st.last_try_at = now;
    }
    if mc.is_null() {
        return false;
    }
    let mut old = state().cache;
    clear_hitbox_global_refs(env, &mut old);
    let mut h = Cache::default();
    let finished = resolve_hitbox(env, &mut h, mc);
    if finished {
        (h.ok, h.use_entity_camera) = hitbox_ok(&h);
        h.resolved = h.ok;
    }
    state().cache = h;
    if !finished {
        return false;
    }
    if !h.ok {
        let now_log = clock::tick_count64();
        let mut st = state();
        if now_log.wrapping_sub(st.last_log) >= 10000 {
            st.last_log = now_log;
            drop(st);
            log::write(b"runtime", b"[WARN] Hitbox JNI incomplete (world/renderGlobal/list?)");
        }
    } else {
        let mut st = state();
        if !st.logged_ok {
            st.logged_ok = true;
            drop(st);
            log::write(b"runtime", b"[OK] Hitbox JNI resolved");
        }
    }
    h.ok
}

/// `HitboxJniReady`.
pub fn hitbox_jni_ready() -> bool {
    state().cache.ok
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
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
fn draw_team_colored_box_vanilla(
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
    dry: bool,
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
    if dry {
        // The live shadow reads only: it draws nothing.
        let aabb = !h.cls_aabb.is_null()
            && !h.mid_aabb_ctor.is_null()
            && !h.cls_render_global.is_null()
            && !h.mid_draw_outlined.is_null();
        return (aabb || (!render_manager.is_null() && !h.mid_render_debug_bb.is_null()), rel);
    }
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

/// `HighlightQuery`: the style for an entity id, or false to skip it.
pub type HighlightQuery<'a> = dyn FnMut(i32, &mut HighlightStyle) -> bool + 'a;

/// `RenderSuspectHighlights`. `thickness` is the `highlight.thickness` setting. With `probe` it draws
/// nothing and records its reads there instead (the live shadow's S7, P9_PLAN.md §4.3): partial ticks
/// and viewer; per entity drawn, its id, interpolated position, yaw, relative box and, for a marker, the
/// view angles.
pub fn render_suspect_highlights(
    env: &dyn Jni,
    mc: Obj,
    thickness: f64,
    query: &mut HighlightQuery<'_>,
    mut probe: Option<&mut Vec<Value>>,
) {
    let dry = probe.is_some();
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
    if let Some(p) = probe.as_deref_mut() {
        p.push(Value::Float(partial_ticks.to_bits()));
        p.extend(viewer.map(|v| Value::Double(v.to_bits())));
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
    let mut begun = false;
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
        if !begun && !dry {
            hitbox_begin_draw_pass(clamp_hitbox_line_width(thickness as i32));
            begun = true;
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
            dry,
        );
        if let Some(p) = probe.as_deref_mut() {
            p.push(Value::Int(entity_id));
            p.extend(interp.map(|v| Value::Double(v.to_bits())));
            p.push(Value::Float(yaw.to_bits()));
            p.extend(r.map(|v| Value::Double(v.to_bits())));
        }
        if drawn && fill > 0.0 && !dry {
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
                if let Some(p) = probe.as_deref_mut() {
                    p.push(Value::Float(view_pitch.to_bits()));
                    p.push(Value::Float(view_yaw.to_bits()));
                    env.delete_local_ref(entity);
                    continue;
                }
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
    if begun {
        gl::glPopAttrib();
    }
    if !self_.is_null() {
        env.delete_local_ref(self_);
    }
    env.delete_local_ref(player_list);
    env.delete_local_ref(render_manager);
}

/// The body of `Java_VigilRenderGlobal_nativeAfterRenderEntities` (inside its tape entry, on the
/// tape env): `on_render(env, mc, mcClass)` is `Runtime::onRenderEntities`.
pub fn after_render_entities(env: &dyn Jni, on_render: &mut dyn FnMut(&dyn Jni, Obj, Obj)) {
    let g = *globals();
    if g.mc_class.is_null() || g.mid_get_minecraft.is_null() {
        return;
    }
    let mc = env.call_static_object_method(g.mc_class, g.mid_get_minecraft, &[]);
    if mc.is_null() || env.exception_check() {
        env.exception_clear();
        return;
    }
    let mc_class = env.get_object_class(mc);
    if !mc_class.is_null() && !env.exception_check() {
        on_render(env, mc, mc_class);
        env.delete_local_ref(mc_class);
    } else {
        env.exception_clear();
    }
    env.delete_local_ref(mc);
}

/// `IsRenderGlobalHookInstalled`.
pub fn is_render_global_hook_installed() -> bool {
    state().hook_installed
}

fn ensure_hitbox_hook_classes(env: &dyn Jni, class_loader: Obj) -> bool {
    if state().hook_classes_ready {
        return true;
    }
    let Some(natives) = NATIVES.get().copied() else { return false };
    let mut loader = class_loader;
    if loader.is_null() {
        loader = globals().inject_class_loader;
    }
    if loader.is_null() {
        return false;
    }
    let hook = load_injected_class(env, loader, c"VigilRenderGlobal", VIGIL_RENDER_GLOBAL);
    let installer = load_injected_class(env, loader, c"VigilHitboxInstaller", VIGIL_HITBOX_INSTALLER);
    let drop_both = || {
        env.delete_local_ref(hook);
        env.delete_local_ref(installer);
    };
    if hook.is_null() || installer.is_null() {
        if !hook.is_null() {
            env.delete_local_ref(hook);
        }
        if !installer.is_null() {
            env.delete_local_ref(installer);
        }
        return false;
    }
    let hook_methods =
        [Native { name: c"nativeAfterRenderEntities", sig: c"()V", fn_ptr: natives.after_render_entities }];
    let installer_methods =
        [Native { name: c"nativeInstallRenderGlobal", sig: c"()V", fn_ptr: natives.install_render_global }];
    if env.register_natives(hook, &hook_methods) != 0 || env.exception_check() {
        drop_both();
        return false;
    }
    if env.register_natives(installer, &installer_methods) != 0 || env.exception_check() {
        drop_both();
        return false;
    }
    let hook_global = env.new_global_ref(hook);
    let installer_global = env.new_global_ref(installer);
    drop_both();
    let mut st = state();
    st.hook_class = hook_global;
    st.installer_class = installer_global;
    if hook_global.is_null() || installer_global.is_null() {
        return false;
    }
    st.hook_classes_ready = true;
    true
}

/// Minecraft's class: the global, else the object's class (owned: delete it when done).
fn mc_class_of(env: &dyn Jni, mc: Obj) -> (Obj, bool) {
    let global = globals().mc_class;
    if !global.is_null() {
        return (global, false);
    }
    let cls = env.get_object_class(mc);
    (cls, !cls.is_null())
}

fn install_render_global_hook_impl(env: &dyn Jni, mc: Obj) -> bool {
    let (hook, installer) = {
        let st = state();
        (st.hook_class, st.installer_class)
    };
    if mc.is_null() || hook.is_null() || installer.is_null() {
        return false;
    }
    let (mc_class, owns) = mc_class_of(env, mc);
    if mc_class.is_null() || env.exception_check() {
        env.exception_clear();
        return false;
    }
    let release = |refs: &[Obj]| {
        for r in refs {
            env.delete_local_ref(*r);
        }
        if owns {
            env.delete_local_ref(mc_class);
        }
    };
    let fid_rg = env.get_field_id(mc_class, c"renderGlobal", RENDER_GLOBAL);
    if fid_rg.is_null() || env.exception_check() {
        release(&[]);
        return false;
    }
    let old_rg = env.get_object_field(mc, fid_rg);
    if old_rg.is_null() || env.exception_check() {
        release(&[]);
        return false;
    }
    if env.is_instance_of(old_rg, hook) {
        release(&[old_rg]);
        state().hook_installed = true;
        return true;
    }
    let ctor = env.get_method_id(hook, c"<init>", c"(Lnet/minecraft/client/Minecraft;)V");
    if ctor.is_null() || env.exception_check() {
        release(&[old_rg]);
        return false;
    }
    let new_rg = env.new_object(hook, ctor, &[Arg::L(mc)]);
    if new_rg.is_null() || env.exception_check() {
        release(&[old_rg]);
        return false;
    }
    let mut mid_copy = Mid::NULL;
    for name in [c"copyRenderGlobalFields", c"copyBfrFields"] {
        mid_copy = env.get_static_method_id(installer, name, COPY_SIG);
        if !mid_copy.is_null() && !env.exception_check() {
            break;
        }
        env.exception_clear();
        mid_copy = Mid::NULL;
    }
    if !mid_copy.is_null() && !env.exception_check() {
        env.call_static_void_method(installer, mid_copy, &[Arg::L(old_rg), Arg::L(new_rg)]);
        if env.exception_check() {
            release(&[new_rg, old_rg]);
            return false;
        }
    } else {
        env.exception_clear();
    }
    env.set_object_field(mc, fid_rg, new_rg);
    if env.exception_check() {
        release(&[new_rg, old_rg]);
        return false;
    }
    release(&[new_rg, old_rg]);
    state().hook_installed = true;
    true
}

/// The body of `Java_VigilHitboxInstaller_nativeInstallRenderGlobal` (inside its tape entry, on the
/// tape env): swaps Minecraft's RenderGlobal for VigilRenderGlobal on the client thread.
pub fn install_render_global(env: &dyn Jni) {
    state().install_scheduled = false;
    let g = *globals();
    if g.mc_class.is_null() || g.mid_get_minecraft.is_null() {
        return;
    }
    let mc = env.call_static_object_method(g.mc_class, g.mid_get_minecraft, &[]);
    if mc.is_null() || env.exception_check() {
        return;
    }
    if !install_render_global_hook_impl(env, mc) {
        log::write(b"runtime", b"[FAIL] RenderGlobal hook install");
    } else {
        log::write(b"runtime", b"[OK] RenderGlobal hook installed");
    }
    env.delete_local_ref(mc);
}

/// `TryInstallRenderGlobalHook`: defines the hook classes and schedules the installer on the client
/// thread. True once installed; false while it is pending.
pub fn try_install_render_global_hook(env: &dyn Jni, mc: Obj, class_loader: Obj) -> bool {
    if state().hook_installed {
        return true;
    }
    if mc.is_null() {
        return false;
    }
    let mut loader = class_loader;
    if loader.is_null() {
        let obj_class = env.find_class(c"java/lang/Object");
        let class_class = env.find_class(c"java/lang/Class");
        if !obj_class.is_null() && !class_class.is_null() && !env.exception_check() {
            let mid_get_class = env.get_method_id(obj_class, c"getClass", c"()Ljava/lang/Class;");
            let mid_get_loader = env.get_method_id(class_class, c"getClassLoader", c"()Ljava/lang/ClassLoader;");
            if !mid_get_class.is_null() && !mid_get_loader.is_null() {
                let mc_cls_obj = env.call_object_method(mc, mid_get_class, &[]);
                if !env.exception_check() && !mc_cls_obj.is_null() {
                    loader = env.call_object_method(mc_cls_obj, mid_get_loader, &[]);
                    if env.exception_check() {
                        env.exception_clear();
                        loader = Obj::NULL;
                    }
                    env.delete_local_ref(mc_cls_obj);
                } else {
                    env.exception_clear();
                }
            }
        } else {
            env.exception_clear();
        }
        if !obj_class.is_null() {
            env.delete_local_ref(obj_class);
        }
        if !class_class.is_null() {
            env.delete_local_ref(class_class);
        }
    }
    if loader.is_null() {
        loader = globals().inject_class_loader;
    }
    if !ensure_hitbox_hook_classes(env, loader) {
        return false;
    }
    if state().install_scheduled {
        return false;
    }
    let installer_class = state().installer_class;
    let (mc_class, owns) = mc_class_of(env, mc);
    if mc_class.is_null() || env.exception_check() {
        env.exception_clear();
        return false;
    }
    let release = |r: Obj| {
        if !r.is_null() {
            env.delete_local_ref(r);
        }
        if owns {
            env.delete_local_ref(mc_class);
        }
    };
    let mid_schedule = env.get_method_id(
        mc_class,
        c"addScheduledTask",
        c"(Ljava/lang/Runnable;)Lcom/google/common/util/concurrent/ListenableFuture;",
    );
    if mid_schedule.is_null() || env.exception_check() {
        release(Obj::NULL);
        return false;
    }
    let installer_ctor = env.get_method_id(installer_class, c"<init>", c"()V");
    if installer_ctor.is_null() || env.exception_check() {
        release(Obj::NULL);
        return false;
    }
    let installer = env.new_object(installer_class, installer_ctor, &[]);
    if installer.is_null() || env.exception_check() {
        release(Obj::NULL);
        return false;
    }
    // The returned future is a local reference the C++ never deletes.
    env.call_object_method(mc, mid_schedule, &[Arg::L(installer)]);
    if env.exception_check() {
        release(installer);
        return false;
    }
    release(installer);
    state().install_scheduled = true;
    false
}
