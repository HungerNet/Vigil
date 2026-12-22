//! `src/game/jvm.{h,cpp}`: the process's Minecraft globals and the small JNI helpers.

use std::sync::{Mutex, MutexGuard, PoisonError};
use vigil_jni::jni::{Jni, Mid, Obj, jni_failed};

pub use vigil_jni::jni::jstring_to_utf8;

/// `g_mcClassGlobal`, `g_midGetMinecraftStatic`, `g_injectClassLoaderGlobal`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Globals {
    /// net.minecraft.client.Minecraft (a global reference).
    pub mc_class: Obj,
    /// Minecraft.getMinecraft().
    pub mid_get_minecraft: Mid,
    /// Minecraft's class loader (a global reference).
    pub inject_class_loader: Obj,
}

static GLOBALS: Mutex<Globals> =
    Mutex::new(Globals { mc_class: Obj(0), mid_get_minecraft: Mid(0), inject_class_loader: Obj(0) });

pub fn globals() -> MutexGuard<'static, Globals> {
    GLOBALS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `minecraft(env)`: Minecraft.getMinecraft() (a local reference), or null.
pub fn minecraft(env: &dyn Jni) -> Obj {
    let g = *globals();
    if g.mc_class.is_null() || g.mid_get_minecraft.is_null() {
        return Obj::NULL;
    }
    let mc = env.call_static_object_method(g.mc_class, g.mid_get_minecraft, &[]);
    if jni_failed(env) {
        return Obj::NULL;
    }
    mc
}
