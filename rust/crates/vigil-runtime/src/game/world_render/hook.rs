//! Vigil's own RenderGlobal in the game: it calls back once the entities are drawn.

use super::super::bytecode::{VIGIL_HITBOX_INSTALLER, VIGIL_RENDER_GLOBAL};
use super::super::jvm::globals;
use super::lookup::load_injected_class;
use super::{COPY_SIG, RENDER_GLOBAL, state};
use crate::log;
use std::sync::OnceLock;
use vigil_jni::jni::{Arg, Jni, Mid, Native, Obj};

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
    // The returned future is a local reference that goes when the call from the game ends.
    env.call_object_method(mc, mid_schedule, &[Arg::L(installer)]);
    if env.exception_check() {
        release(installer);
        return false;
    }
    release(installer);
    state().install_scheduled = true;
    false
}
