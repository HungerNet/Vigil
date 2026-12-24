//! `src/game/chat.{h,cpp}`: the new chat lines since the last poll, read from the chat GUI's line list
//! (newest first) up to the line seen last (held as a weak reference).

use super::class_finder::find_class;
use super::jvm::jstring_to_utf8;
use super::mc::{chat_gui_object, modern, resolve_field, resolve_instance_method};
use super::minecraft_util::{strip_minecraft_formatting, trim};
use crate::log;
use vigil_jni::jni::{Arg, Fid, Jni, Mid, Obj, jni_failed};

/// `ChatReader`.
#[derive(Debug, Default)]
pub struct ChatReader {
    resolved: bool,
    resolve_failed: bool,
    available: bool,
    primed: bool,
    lines_read: i32,
    newest: Obj,
    f_lines: Fid,
    m_size: Mid,
    m_get: Mid,
    m_component: Mid,
    m_text: Mid,
}

impl ChatReader {
    pub fn available(&self) -> bool {
        self.available
    }
    pub fn lines_read(&self) -> i32 {
        self.lines_read
    }

    /// What a 1.8.9 calls them.
    fn look_up(&mut self, env: &dyn Jni, chat_gui: Obj) {
        let gui_class = env.get_object_class(chat_gui);
        self.f_lines = resolve_field(env, gui_class, c"Ljava/util/List;", Some(c"chatLines"), Some(c"h"));
        env.delete_local_ref(gui_class);
        let list = env.find_class(c"java/util/List");
        if !list.is_null() {
            self.m_size = env.get_method_id(list, c"size", c"()I");
            self.m_get = env.get_method_id(list, c"get", c"(I)Ljava/lang/Object;");
            env.delete_local_ref(list);
        }
        jni_failed(env);
        let line = find_class(env, c"net/minecraft/client/gui/ChatLine");
        if !line.is_null() {
            self.m_component = resolve_instance_method(
                env,
                line,
                c"()Lnet/minecraft/util/IChatComponent;",
                Some(c"getChatComponent"),
                Some(c"a"),
            );
            env.delete_local_ref(line);
        }
        let comp = find_class(env, c"net/minecraft/util/IChatComponent");
        if !comp.is_null() {
            self.m_text =
                resolve_instance_method(env, comp, c"()Ljava/lang/String;", Some(c"getUnformattedText"), Some(c"c"));
            env.delete_local_ref(comp);
        }
    }

    fn resolve(&mut self, env: &dyn Jni, chat_gui: Obj) -> bool {
        if self.resolved {
            return true;
        }
        if self.resolve_failed {
            return false;
        }
        if let Some(game) = modern(env) {
            let ids = game.chat_ids();
            (self.f_lines, self.m_size, self.m_get) = (ids.lines, ids.size, ids.get);
            (self.m_component, self.m_text) = (ids.component, ids.text);
        } else {
            self.look_up(env, chat_gui);
        }
        self.resolved = !self.f_lines.is_null()
            && !self.m_size.is_null()
            && !self.m_get.is_null()
            && !self.m_component.is_null()
            && !self.m_text.is_null();
        if !self.resolved {
            self.resolve_failed = true;
        }
        log::write(
            b"runtime",
            format!(
                "chat reader: resolved={} (lines={} component={} text={})",
                i32::from(self.resolved),
                i32::from(!self.f_lines.is_null()),
                i32::from(!self.m_component.is_null()),
                i32::from(!self.m_text.is_null())
            )
            .as_bytes(),
        );
        self.resolved
    }

    /// `reset`: the next poll primes again (reads no old lines).
    pub fn reset(&mut self, env: &dyn Jni) {
        if !self.newest.is_null() {
            env.delete_weak_global_ref(self.newest);
        }
        self.newest = Obj::NULL;
        self.primed = false;
    }

    /// `poll`: the lines added since the last poll, oldest first (formatting stripped, trimmed, Vigil's own
    /// lines left out; at most 60).
    pub fn poll(&mut self, env: &dyn Jni, mc: Obj) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        if mc.is_null() {
            return out;
        }
        let gui = chat_gui_object(env, mc);
        if gui.is_null() {
            return out;
        }
        if !self.resolve(env, gui) {
            env.delete_local_ref(gui);
            return out;
        }
        let lines = env.get_object_field(gui, self.f_lines);
        env.delete_local_ref(gui);
        if lines.is_null() || jni_failed(env) {
            return out;
        }
        self.available = true;
        let n = env.call_int_method(lines, self.m_size, &[]);
        if jni_failed(env) || n <= 0 {
            env.delete_local_ref(lines);
            return out;
        }
        let first = env.call_object_method(lines, self.m_get, &[Arg::I(0)]);
        if first.is_null() || jni_failed(env) {
            env.delete_local_ref(lines);
            return out;
        }
        let unchanged = !self.newest.is_null() && env.is_same_object(first, self.newest);
        if !unchanged {
            if self.primed {
                for i in 0..n.min(60) {
                    let line = if i == 0 {
                        env.new_local_ref(first)
                    } else {
                        env.call_object_method(lines, self.m_get, &[Arg::I(i)])
                    };
                    if line.is_null() || jni_failed(env) {
                        break;
                    }
                    let seen = !self.newest.is_null() && env.is_same_object(line, self.newest);
                    if seen {
                        env.delete_local_ref(line);
                        break;
                    }
                    let comp = env.call_object_method(line, self.m_component, &[]);
                    if !comp.is_null() && !jni_failed(env) {
                        let js = env.call_object_method(comp, self.m_text, &[]);
                        if !js.is_null() && !jni_failed(env) {
                            let text = trim(&strip_minecraft_formatting(&jstring_to_utf8(env, js))).to_vec();
                            if !text.is_empty() && !text.starts_with(b"[Vigil]") {
                                out.push(text);
                            }
                        }
                        if !js.is_null() {
                            env.delete_local_ref(js);
                        }
                        env.delete_local_ref(comp);
                    }
                    env.delete_local_ref(line);
                }
                out.reverse();
                self.lines_read += out.len() as i32;
            }
            if !self.newest.is_null() {
                env.delete_weak_global_ref(self.newest);
            }
            self.newest = env.new_weak_global_ref(first);
            self.primed = true;
        }
        env.delete_local_ref(first);
        env.delete_local_ref(lines);
        out
    }
}
