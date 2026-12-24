//! The classes, fields and methods of the game that the highlight needs.

use super::super::class_finder::find_class;
use super::super::mc::{resolve_field, resolve_field_flex, resolve_instance_method, resolve_static_method};
use super::{AABB, Cache, DRAW_OUTLINED, LOAD_CLASS, RENDER_GLOBAL, WORLD, WORLD_CLIENT, state};
use crate::{clock, log};
use std::ffi::CStr;
use vigil_jni::jni::{Arg, Fid, Jni, Mid, Obj};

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
pub(super) fn load_injected_class(env: &dyn Jni, loader: Obj, name: &CStr, bytes: &[u8]) -> Obj {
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
