//! The runtime's boundary to the window and the platform (P9_PLAN.md §3, `RuntimeEnv`): the inputs
//! `src/game/win_taps.h` reads, each recorded on the tape here as the C++ taps record them. Production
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
    pub fn window_from_dc(&self, hdc: usize) -> usize {
        record::begin(tag::WIN, wop::WINDOW_FROM_DC, vec![]);
        let w = self.0.window_from_dc(hdc);
        record::end(tag::WIN, vec![Value::U64(w as u64)]);
        w
    }
    pub fn client_rect(&self, hwnd: usize) -> Option<[i32; 4]> {
        record::begin(tag::WIN, wop::CLIENT_RECT, vec![Value::U64(hwnd as u64)]);
        let (ok, r) = self.0.client_rect(hwnd);
        let mut ins = vec![Value::Bool(ok)];
        ins.extend(r.map(Value::Int));
        record::end(tag::WIN, ins);
        ok.then_some(r)
    }
    pub fn map_virtual_key(&self, code: u32, map_type: u32) -> u32 {
        record::begin(tag::WIN, wop::MAP_VIRTUAL_KEY, vec![Value::U64(code.into()), Value::U64(map_type.into())]);
        let v = self.0.map_virtual_key(code, map_type);
        record::end(tag::WIN, vec![Value::U64(v.into())]);
        v
    }
    pub fn key_state(&self, vk: i32) -> i16 {
        record::begin(tag::WIN, wop::KEY_STATE, vec![Value::Int(vk)]);
        let v = self.0.key_state(vk);
        record::end(tag::WIN, vec![Value::Int(v.into())]);
        v
    }
    pub fn key_name(&self, vk: i32) -> Vec<u8> {
        record::begin(tag::WIN, wop::KEY_NAME, vec![Value::Int(vk)]);
        let v = self.0.key_name(vk);
        record::end(tag::WIN, vec![Value::bytes(&v)]);
        v
    }
    pub fn set_cursor(&self, id: usize) {
        record::begin(tag::WIN, wop::SET_CURSOR, vec![Value::U64(id as u64)]);
        self.0.set_cursor(id);
        record::end(tag::WIN, vec![]);
    }
    pub fn shell_open(&self, path: &[u8]) {
        record::begin(tag::WIN, wop::SHELL_OPEN, vec![Value::bytes(path)]);
        let r = self.0.shell_open(path);
        record::end(tag::WIN, vec![Value::U64(r as u64)]);
    }
    pub fn signal_launcher(&self) -> bool {
        let kind: Vec<u8> = "Ready".encode_utf16().flat_map(u16::to_le_bytes).collect();
        record::begin(tag::PLATFORM, pop::SIGNAL_LAUNCHER, vec![Value::bytes(&kind)]);
        let ok = self.0.signal_launcher();
        record::end(tag::PLATFORM, vec![Value::Bool(ok)]);
        ok
    }
    pub fn present_hook_slots(&self) -> i32 {
        record::begin(tag::PLATFORM, pop::PRESENT_HOOK_SLOTS, vec![]);
        let v = self.0.present_hook_slots();
        record::end(tag::PLATFORM, vec![Value::Int(v)]);
        v
    }
    pub fn window_hook_active(&self) -> bool {
        record::begin(tag::PLATFORM, pop::WINDOW_HOOK_ACTIVE, vec![]);
        let v = self.0.window_hook_active();
        record::end(tag::PLATFORM, vec![Value::Bool(v)]);
        v
    }
    pub fn jvm_attached(&self) -> bool {
        self.0.jvm_attached()
    }
    pub fn with_current_env(&self, f: &mut dyn FnMut(&dyn Jni)) {
        self.0.with_current_env(f);
    }
}
