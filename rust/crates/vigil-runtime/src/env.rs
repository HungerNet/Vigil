//! The runtime's boundary to the window and the platform (P9_PLAN.md §3, `RuntimeEnv`): the inputs
//! of `src/game/win_taps.h`, each recorded on the tape as the C++ runtime's were. Production
//! implements [`Platform`] with Win32 and the DLL's hooks; the replay implements it from the tape.

use crate::sys;
use vigil_jni::jni::Jni;
use vigil_jni::record;
use vigil_jni::tape::{Value, tag};
use vigil_jni::taps::{platform as pop, win as wop};

/// What the runtime asks the window and the platform. The Win32 reads have production defaults.
pub trait Platform: Send {
    fn window_from_dc(&self, hdc: usize) -> usize {
        sys::win::window_from_dc(hdc)
    }
    fn client_rect(&self, hwnd: usize) -> (bool, [i32; 4]) {
        sys::win::client_rect(hwnd)
    }
    fn map_virtual_key(&self, code: u32, map_type: u32) -> u32 {
        sys::win::map_virtual_key(code, map_type)
    }
    fn key_state(&self, vk: i32) -> i16 {
        sys::win::key_state(vk)
    }
    fn key_name(&self, vk: i32) -> Vec<u8> {
        vigil_ui::widgets::key_name(vk).into_bytes()
    }
    fn set_cursor(&self, id: usize) {
        sys::win::set_system_cursor(id);
    }
    fn shell_open(&self, path: &[u8]) -> usize {
        sys::win::shell_open(path)
    }
    /// `platform::signalLauncher(L"Ready")`: whether the launcher waited.
    fn signal_launcher(&self) -> bool;
    fn present_hook_slots(&self) -> i32;
    fn window_hook_active(&self) -> bool;
    /// The game's window now, 0 where nobody follows it.
    fn game_window(&self) -> usize {
        0
    }
    /// `g_jvm != nullptr`.
    fn jvm_attached(&self) -> bool;
    /// Runs `f` with the current thread's JNI environment (`currentEnv()`), if it has one.
    fn with_current_env(&self, f: &mut dyn FnMut(&dyn Jni));
}

/// The recorded calls (`taps::*`).
pub struct Env(pub Box<dyn Platform>);

impl std::fmt::Debug for Env {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Env")
    }
}

impl Env {
    /// One outward call on `tag` (the tape answers while replaying).
    fn ex(tag: u8, op: u16, outs: Vec<Value>, live: impl FnOnce() -> Vec<Value>) -> Vec<Value> {
        record::exchange(tag, op, outs, live)
    }
    pub fn window_from_dc(&self, hdc: usize) -> usize {
        let ins =
            Env::ex(tag::WIN, wop::WINDOW_FROM_DC, vec![], || vec![Value::U64(self.0.window_from_dc(hdc) as u64)]);
        ins.first().map_or(0, |v| v.as_u64() as usize)
    }
    pub fn client_rect(&self, hwnd: usize) -> Option<[i32; 4]> {
        let ins = Env::ex(tag::WIN, wop::CLIENT_RECT, vec![Value::U64(hwnd as u64)], || {
            let (ok, r) = self.0.client_rect(hwnd);
            let mut ins = vec![Value::Bool(ok)];
            ins.extend(r.map(Value::Int));
            ins
        });
        let ok = ins.first().is_some_and(Value::as_bool);
        let r: [i32; 4] = std::array::from_fn(|k| ins.get(k + 1).map_or(0, |v| v.as_i64() as i32));
        ok.then_some(r)
    }
    pub fn map_virtual_key(&self, code: u32, map_type: u32) -> u32 {
        let outs = vec![Value::U64(code.into()), Value::U64(map_type.into())];
        let ins = Env::ex(tag::WIN, wop::MAP_VIRTUAL_KEY, outs, || {
            vec![Value::U64(self.0.map_virtual_key(code, map_type).into())]
        });
        ins.first().map_or(0, |v| v.as_u64() as u32)
    }
    pub fn key_state(&self, vk: i32) -> i16 {
        let ins =
            Env::ex(tag::WIN, wop::KEY_STATE, vec![Value::Int(vk)], || vec![Value::Int(self.0.key_state(vk).into())]);
        ins.first().map_or(0, |v| v.as_i64() as i16)
    }
    pub fn key_name(&self, vk: i32) -> Vec<u8> {
        let ins = Env::ex(tag::WIN, wop::KEY_NAME, vec![Value::Int(vk)], || vec![Value::bytes(&self.0.key_name(vk))]);
        ins.first().map_or_else(Vec::new, |v| v.as_bytes().to_vec())
    }
    pub fn set_cursor(&self, id: usize) {
        Env::ex(tag::WIN, wop::SET_CURSOR, vec![Value::U64(id as u64)], || {
            self.0.set_cursor(id);
            vec![]
        });
    }
    pub fn shell_open(&self, path: &[u8]) {
        Env::ex(tag::WIN, wop::SHELL_OPEN, vec![Value::bytes(path)], || {
            vec![Value::U64(self.0.shell_open(path) as u64)]
        });
    }
    pub fn signal_launcher(&self) -> bool {
        let kind: Vec<u8> = "Ready".encode_utf16().flat_map(u16::to_le_bytes).collect();
        let ins = Env::ex(tag::PLATFORM, pop::SIGNAL_LAUNCHER, vec![Value::bytes(&kind)], || {
            vec![Value::Bool(self.0.signal_launcher())]
        });
        ins.first().is_some_and(Value::as_bool)
    }
    pub fn present_hook_slots(&self) -> i32 {
        let ins =
            Env::ex(tag::PLATFORM, pop::PRESENT_HOOK_SLOTS, vec![], || vec![Value::Int(self.0.present_hook_slots())]);
        ins.first().map_or(0, |v| v.as_i64() as i32)
    }
    pub fn window_hook_active(&self) -> bool {
        let ins =
            Env::ex(tag::PLATFORM, pop::WINDOW_HOOK_ACTIVE, vec![], || vec![Value::Bool(self.0.window_hook_active())]);
        ins.first().is_some_and(Value::as_bool)
    }
    /// Not on the tape: asked only where the game draws Vigil's picture, which leaves no recording that could be replayed.
    pub fn game_window(&self) -> usize {
        self.0.game_window()
    }
    pub fn jvm_attached(&self) -> bool {
        self.0.jvm_attached()
    }
    pub fn with_current_env(&self, f: &mut dyn FnMut(&dyn Jni)) {
        self.0.with_current_env(f);
    }
}
