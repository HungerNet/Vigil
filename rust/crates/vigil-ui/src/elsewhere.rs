//! `sys` where there is no Windows (docs/plans/LINUX_MACOS.md): what Windows does for Vigil there, the program that Vigil runs in does here.
//! The game does it, through Java, and Vigil asks it. The local time comes from the C library.
#![allow(unsafe_code)]

use std::ffi::{c_char, c_long};
use std::path::PathBuf;
use std::sync::OnceLock;

/// What the program that Vigil runs in does for it. Without one there is no clipboard and no sound.
#[derive(Clone, Copy, Debug)]
pub struct Host {
    pub clipboard: fn() -> Option<String>,
    pub copy: fn(&str),
    /// A complete WAV file. Returns at once.
    pub play: fn(&'static [u8]),
    pub stop_sound: fn(),
}

static HOST: OnceLock<Host> = OnceLock::new();

/// Once: a second one is not taken.
pub fn set_host(host: Host) -> bool {
    HOST.set(host).is_ok()
}

/// The clipboard's text, with every character outside of ASCII as a question mark: a text field takes ASCII alone.
pub fn clipboard_text() -> Option<Vec<u8>> {
    let text = (HOST.get()?.clipboard)()?;
    Some(text.chars().map(|c| if c.is_ascii() { c as u8 } else { b'?' }).collect())
}

/// `text`: UTF-8, up to the first NUL.
pub fn copy_to_clipboard(text: &[u8]) {
    if let Some(host) = HOST.get() {
        let end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
        (host.copy)(&String::from_utf8_lossy(&text[..end]));
    }
}

/// What the clipboard holds for an import: its text (under 9 MB). A copied file is there as its path or `file://` address, one in each line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClipboardImport {
    pub files: Vec<PathBuf>,
    pub text: Vec<u8>,
}

pub fn read_clipboard_for_import() -> ClipboardImport {
    import_of(HOST.get().and_then(|h| (h.clipboard)()).unwrap_or_default())
}

fn import_of(text: String) -> ClipboardImport {
    let files: Option<Vec<PathBuf>> = text.lines().take(33).map(file_of).collect();
    match files {
        Some(files) if (1..=32).contains(&files.len()) => ClipboardImport { files, text: Vec::new() },
        _ if text.len() >= 9 * 1024 * 1024 => ClipboardImport::default(),
        _ => ClipboardImport { files: Vec::new(), text: text.into_bytes() },
    }
}

/// The file that a line names, if it is there.
fn file_of(line: &str) -> Option<PathBuf> {
    let line = line.trim_end();
    let path = match line.strip_prefix("file://") {
        Some(address) => PathBuf::from(plain(&address[address.find('/')?..])?),
        None => PathBuf::from(line),
    };
    (path.is_absolute() && path.is_file()).then_some(path)
}

/// An address with its `%20` and the like put back.
fn plain(address: &str) -> Option<String> {
    let mut out = Vec::with_capacity(address.len());
    let mut rest = address.bytes();
    while let Some(b) = rest.next() {
        out.push(if b == b'%' {
            let digit = |b: Option<u8>| char::from(b?).to_digit(16);
            (digit(rest.next())? * 16 + digit(rest.next())?) as u8
        } else {
            b
        });
    }
    String::from_utf8(out).ok()
}

pub fn play_wav(wav: &'static [u8]) {
    if let Some(host) = HOST.get() {
        (host.play)(wav);
    }
}

pub fn stop_sound() {
    if let Some(host) = HOST.get() {
        (host.stop_sound)();
    }
}

/// The keys that `widgets::key_name` has no name for, as an American keyboard has them; Windows asks the user's own.
pub fn key_name_text(vk: i32) -> Option<String> {
    let name = match vk {
        0x30..=0x39 | 0x41..=0x5A => return Some(char::from(vk as u8).to_string()),
        0x60..=0x69 => return Some(format!("Num {}", vk - 0x60)),
        0x08 => "Backspace",
        0x09 => "Tab",
        0x0D => "Enter",
        0x13 => "Pause",
        0x14 => "Caps Lock",
        0x1B => "Esc",
        0x20 => "Space",
        0x2C => "Print Screen",
        0x5B | 0x5C if cfg!(target_os = "macos") => "Command",
        0x5B | 0x5C => "Super",
        0x6A => "Num *",
        0x6B => "Num +",
        0x6D => "Num -",
        0x6E => "Num .",
        0x6F => "Num /",
        0x90 => "Num Lock",
        0x91 => "Scroll Lock",
        0xBA => ";",
        0xBB => "=",
        0xBC => ",",
        0xBD => "-",
        0xBE => ".",
        0xBF => "/",
        0xC0 => "`",
        0xDB => "[",
        0xDC => "\\",
        0xDD => "]",
        0xDE => "'",
        _ => return None,
    };
    Some(name.into())
}

/// Old OpenGL, with which the highlight of 1.8.9 is drawn (`vigil-runtime`'s `world_render`). That version stays with Windows; a recording of it
/// can be replayed here, and then nothing is drawn.
macro_rules! old_opengl {
    ({ $($name:ident($($t:ty),*);)* } { $($constant:ident)* }) => {
        $(#[allow(non_snake_case)] pub fn $name($(_: $t),*) {})*
        $(pub const $constant: u32 = 0;)*
    };
}
old_opengl! { {
    glBegin(u32); glBlendFunc(u32, u32); glColor4f(f32, f32, f32, f32); glDepthMask(u8); glDisable(u32); glEnable(u32); glEnd();
    glLineWidth(f32); glPopAttrib(); glPopMatrix(); glPushAttrib(u32); glPushMatrix(); glRotatef(f32, f32, f32, f32);
    glScalef(f32, f32, f32); glTranslated(f64, f64, f64); glVertex2f(f32, f32); glVertex3d(f64, f64, f64);
} {
    BLEND COLOR_BUFFER_BIT CULL_FACE DEPTH_BUFFER_BIT DEPTH_TEST ENABLE_BIT FOG LIGHTING LINES LINE_BIT LINE_LOOP ONE_MINUS_SRC_ALPHA QUADS
    SRC_ALPHA TEXTURE_2D TRIANGLES TRIANGLE_FAN TRIANGLE_STRIP
} }

/// The C library's `struct tm`, the same on Linux and macOS.
#[repr(C)]
struct Tm {
    sec: i32,
    min: i32,
    hour: i32,
    mday: i32,
    mon: i32,
    year: i32,
    wday: i32,
    yday: i32,
    isdst: i32,
    from_utc: c_long,
    zone: *const c_char,
}

unsafe extern "C" {
    fn localtime_r(t: *const i64, tm: *mut Tm) -> *mut Tm;
}

/// The local time of `t` (seconds since 1970): year, month 1–12, day, hour, minute, second. None outside of the years that Windows' has.
pub fn local_time(t: i64) -> Option<(i32, i32, i32, i32, i32, i32)> {
    if !(0..=32_536_799_999).contains(&t) {
        return None;
    }
    let (zone, isdst) = (std::ptr::null(), 0);
    let mut tm = Tm { sec: 0, min: 0, hour: 0, mday: 0, mon: 0, year: 0, wday: 0, yday: 0, isdst, from_utc: 0, zone };
    // SAFETY: a `time_t` (64 bits on every system Vigil is built for) to read and a `struct tm` to write.
    if unsafe { localtime_r(&t, &mut tm) }.is_null() {
        return None;
    }
    Some((tm.year + 1900, tm.mon + 1, tm.mday, tm.hour, tm.min, tm.sec))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copied_files_are_files_and_everything_else_is_text() {
        let dir = std::env::temp_dir().join(format!("vigil elsewhere {}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (one, two) = (dir.join("one.json"), dir.join("zwei ü.json"));
        for f in [&one, &two] {
            std::fs::write(f, "{}").unwrap();
        }
        let address = format!("file://{}", dir.join("zwei %C3%BC.json").display()).replace(' ', "%20");
        assert_eq!(import_of(format!("{}\n{address}\n", one.display())).files, [one.clone(), two.clone()]);
        assert_eq!(import_of(format!("file://localhost{}", one.display())).files, [one.clone()]);
        for text in ["", "{\"players\": []}", "/no/such/file", "file:///no/such%file", "one.json"] {
            let import = import_of(text.into());
            assert!(import.files.is_empty() && import.text == text.as_bytes(), "{text}");
        }
        let mixed = format!("{}\nand more", one.display());
        assert_eq!(import_of(mixed.clone()).text, mixed.as_bytes());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_local_time_has_the_years_that_windows_has() {
        let (year, month, day, ..) = local_time(1_766_500_000).unwrap(); // 2025-12-23, 14:26 UTC
        assert_eq!((year, month), (2025, 12));
        assert!((23..=24).contains(&day));
        assert!(local_time(-1).is_none() && local_time(32_536_800_000).is_none());
    }
}
