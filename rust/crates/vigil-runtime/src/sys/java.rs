//! Java on any thread (docs/plans/LINUX_MACOS.md, X4), and with it what Windows does for Vigil elsewhere: the clipboard and the sounds.

use crate::game::bootstrap;
use crate::names::Named;
use vigil_jni::jni::{Jni, Obj};
use vigil_jni::sys::{RawJni, vm_attach_current_thread, vm_detach_current_thread, vm_get_env};

/// Runs `f` with this thread's Java, which it is given for as long as that takes. None: no Java.
pub fn in_java<T>(f: impl FnOnce(&dyn Jni) -> T) -> Option<T> {
    in_the_java_of(bootstrap::vm(), f)
}

/// The same with the machine `vm` (0: none).
pub fn in_the_java_of<T>(vm: usize, f: impl FnOnce(&dyn Jni) -> T) -> Option<T> {
    if vm == 0 {
        return None;
    }
    let (_, mut env) = vm_get_env(vm);
    let visits = env == 0;
    if visits {
        env = vm_attach_current_thread(vm).1;
        if env == 0 {
            return None;
        }
    }
    // SAFETY: this thread's environment, as Java just gave it; the thread stays attached until `f` is done.
    let jni = Named(unsafe { RawJni::new(env) });
    let mut answer = None;
    if jni.push_local_frame(64) == 0 {
        answer = Some(f(&jni));
        jni.exception_clear();
        jni.pop_local_frame(Obj::NULL);
    }
    jni.exception_clear();
    if visits {
        vm_detach_current_thread(vm);
    }
    answer
}

#[cfg(not(windows))]
pub use serve::serve;

#[cfg(not(windows))]
mod serve {
    use super::*;
    use crate::{java, log};
    use std::sync::OnceLock;
    use std::sync::mpsc::{Sender, channel};

    enum Wish {
        Play(&'static [u8]),
        Silence,
    }

    /// The interface gets its clipboard and its sounds from Java from now on.
    pub fn serve() {
        vigil_ui::sys::set_host(vigil_ui::sys::Host {
            clipboard: || said("the clipboard", in_java(java::clipboard)?),
            copy: |text| {
                in_java(|env| java::copy(env, text)).and_then(|a| said("the clipboard", a));
            },
            play: |wav| wish(Wish::Play(wav)),
            stop_sound: || wish(Wish::Silence),
        });
    }

    fn said<T>(what: &str, answer: java::Answer<T>) -> Option<T> {
        answer.map_err(|why| log::write(b"ui", format!("{what}: {why}").as_bytes())).ok()
    }

    /// Opening the sound card can take a while, so the sounds have a thread of their own.
    fn wish(wish: Wish) {
        static WISHES: OnceLock<Option<Sender<Wish>>> = OnceLock::new();
        let wishes = WISHES.get_or_init(|| {
            let (send, wishes) = channel();
            let serve = move || {
                let (mut playing, mut failed) = (Obj::NULL, false);
                for wish in wishes {
                    in_java(|env| {
                        java::silence(env, std::mem::take(&mut playing));
                        let Wish::Play(wav) = wish else { return };
                        match java::play(env, wav) {
                            Ok(clip) => playing = clip,
                            // Once: without a sound card it would be every sound.
                            Err(why) if !failed => {
                                failed = true;
                                log::write(b"ui", format!("no sound: {why}").as_bytes());
                            }
                            Err(_) => {}
                        }
                    });
                }
            };
            std::thread::Builder::new().name("vigil-sound".into()).spawn(serve).ok().map(|_| send)
        });
        if let Some(wishes) = wishes {
            let _ = wishes.send(wish);
        }
    }
}
