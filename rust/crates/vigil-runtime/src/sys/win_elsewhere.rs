//! The window, where there is no Windows. Step X3 of docs/plans/LINUX_MACOS.md asks the game in its place; until then nobody knows its size.

pub fn window_from_dc(_hdc: usize) -> usize {
    0
}

/// OpenGL is the game's business: it draws Vigil's picture (`game/modern/picture.rs`).
pub fn has_gl_context() -> bool {
    false
}

pub fn client_rect(_hwnd: usize) -> (bool, [i32; 4]) {
    (false, [0; 4])
}

pub fn map_virtual_key(_code: u32, _map_type: u32) -> u32 {
    0
}

pub fn key_state(_vk: i32) -> i16 {
    0
}

pub fn set_system_cursor(_id: usize) {}

/// 0: not opened.
pub fn shell_open(_path: &[u8]) -> usize {
    0
}
