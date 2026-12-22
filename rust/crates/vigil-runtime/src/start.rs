//! What the bootstrap thread does before the claim (`mainThread` in `src/platform/dllmain.cpp`,
//! P9_COMPLETION_PLAN.md §3): the data folder, the hidden switches, the log and its first line, the
//! runtime tape. The C++ platform keeps the same steps for the C++ runtime (`cppStart`) until Stage 3.

use crate::game::failure::{self, entry};
use crate::ui_host::{BUILD_ID, VERSION};
use crate::{log, paths, sys};
use std::ffi::OsString;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use vigil_formats::json::{self, Value};
use vigil_jni::record;

/// `diagnostics::Switches` (`src/core/diagnostics.h`, P9_PLAN.md D12), read before the registry exists.
/// `diagnostics.jniShadow` is the C++ runtime's alone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Switches {
    /// `diagnostics.runtime` is 1: the C++ runtime drives.
    pub cpp: bool,
    pub record_tape: bool,
}

impl Switches {
    /// The switches in config.json's text, with the registry's rules: a boolean from true/false or a number
    /// (non-zero); the runtime from a number (rounded, clamped to 0-2) or a boolean. Anything missing or
    /// unreadable keeps its default.
    pub fn parse(config: &[u8]) -> Switches {
        let mut out = Switches::default();
        let Ok(root) = json::parse(config) else { return out };
        for (key, v) in root.get("settings").members() {
            if key.as_slice() == b"diagnostics.runtime" {
                if v.is_bool() {
                    out.cpp = v.as_bool();
                } else if v.is_number() && v.as_number().is_finite() {
                    out.cpp = v.as_number().round().clamp(0.0, 2.0) == 1.0;
                }
            } else if key.as_slice() == b"diagnostics.recordTape" {
                if v.is_bool() {
                    out.record_tape = v.as_bool();
                } else if v.is_number() {
                    out.record_tape = v.as_number() != 0.0;
                }
            }
        }
        out
    }
}

/// How [`start`] ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Started {
    /// The Rust runtime is installed and drives.
    Rust,
    /// The setting asks for the C++ runtime. Nothing was done: its own start writes the log and the tape.
    CppWanted,
    /// The runtime could not be installed. The log and the tape (if asked for) run.
    Failed,
}

/// Everything before the claim, for the DLL at `dll_path`; `install` puts the runtime over the platform.
pub fn start(dll_path: &Path, install: impl FnOnce() -> bool) -> Started {
    let data = paths::data_directory(dll_path.parent().unwrap_or(Path::new("")));
    let config = std::fs::read(data.join("config.json")).ok();
    let switches = config.as_deref().map_or_else(Switches::default, Switches::parse);
    if switches.cpp {
        return Started::CppWanted;
    }
    log::init(&data.join("logs"));
    let mut line = format!("runtime {VERSION} (build {BUILD_ID}) loaded from ").into_bytes();
    line.extend_from_slice(&sys::ansi(dll_path));
    log::write(b"vigil", &line);
    if switches.record_tape {
        start_tape(&data, config.as_deref());
    }
    if failure::planted() == Some(entry::START) {
        panic!("planted by the probe");
    }
    if !install() {
        return Started::Failed;
    }
    log::write(b"vigil", b"the Rust runtime drives");
    Started::Rust
}

/// `startTape`: records the runtime tape from here, before the first JNI call (G11), to `<data>\tapes`,
/// capped at 10 minutes or 256 MB (the game continues).
fn start_tape(data: &Path, config: Option<&[u8]>) {
    let t = sys::local_time();
    let name =
        format!("{:04}{:02}{:02}-{:02}{:02}{:02}-rust.vtape", t.year, t.month, t.day, t.hour, t.minute, t.second);
    let path = data.join("tapes").join(name);
    let header = tape_header(&sys::os_build(), &anonymous(&sys::command_line(), std::env::var_os), config);
    match record::start(&path, &header, record::DEFAULT_MAX_BYTES, record::DEFAULT_MAX_MS) {
        Ok(()) => {
            let mut line = b"recording the runtime tape to ".to_vec();
            line.extend_from_slice(&sys::ansi(&path));
            line.extend_from_slice(b" (at most 10 minutes or 256 MB)");
            log::write(b"vigil", &line);
        }
        Err(_) => log::write(b"vigil", b"the runtime tape could not be started (2)"),
    }
}

/// The header (P9_PLAN.md §4.2): the recording runtime and the initial config.json, which strict replay
/// starts from.
fn tape_header(os: &str, command_line: &str, config: Option<&[u8]>) -> String {
    let mut header = Value::object();
    header.set("vigil", Value::str(VERSION));
    header.set("build", Value::str(BUILD_ID));
    header.set("runtime", Value::str("rust"));
    header.set("os", Value::str(os));
    header.set("commandLine", Value::str(command_line));
    if let Some(text) = config {
        header.set("config", Value::str(text));
    }
    json::write_string(&header, -1)
}

/// `anonymousCommandLine`: the command line with the user's folder and name removed (P9_PLAN.md D15).
fn anonymous(line: &[u16], var: impl Fn(&'static str) -> Option<OsString>) -> String {
    let mut line = line.to_vec();
    for name in ["USERPROFILE", "USERNAME"] {
        let value: Vec<u16> = var(name).map_or_else(Vec::new, |v| v.encode_wide().collect());
        if value.len() >= 2 {
            let with: Vec<u16> = format!("%{name}%").encode_utf16().collect();
            line = replace_ignoring_case(&line, &value, &with);
        }
    }
    String::from_utf16_lossy(&line)
}

/// Every `needle` in `text` (ASCII case ignored, as the CRT's `towlower` does in the "C" locale) as `with`.
fn replace_ignoring_case(text: &[u16], needle: &[u16], with: &[u16]) -> Vec<u16> {
    let lower = |c: u16| if (u16::from(b'A')..=u16::from(b'Z')).contains(&c) { c + 32 } else { c };
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        let here = text[i..].len() >= needle.len() && text[i..].iter().zip(needle).all(|(&a, &b)| lower(a) == lower(b));
        if here {
            out.extend_from_slice(with);
            i += needle.len();
        } else {
            out.push(text[i]);
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::declarations::register_runtime_settings;
    use crate::registry::Settings;

    /// The switches are what the registry reads from the same file.
    #[test]
    fn switches_follow_the_registry() {
        let mut s = Settings::new(b"test");
        register_runtime_settings(&mut s);
        let key = |s: &Settings, k: &str| s.all().iter().position(|x| x.key == k).expect("declared");
        let (runtime, tape) = (key(&s, "diagnostics.runtime"), key(&s, "diagnostics.recordTape"));
        let path = std::env::temp_dir().join(format!("vigil-switches-{}.json", std::process::id()));
        s.set_path(&path);
        let _serial = crate::log::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner()); // a load can log
        let cases = [
            r#"{"settings":{}}"#,
            r#"{"settings":{"diagnostics.runtime":1,"diagnostics.recordTape":true}}"#,
            r#"{"settings":{"diagnostics.runtime":2,"diagnostics.recordTape":0}}"#,
            r#"{"settings":{"diagnostics.runtime":1.4,"diagnostics.recordTape":0.5}}"#,
            r#"{"settings":{"diagnostics.runtime":1.5,"diagnostics.recordTape":-1}}"#,
            r#"{"settings":{"diagnostics.runtime":0.5}}"#,
            r#"{"settings":{"diagnostics.runtime":-3}}"#,
            r#"{"settings":{"diagnostics.runtime":true}}"#,
            r#"{"settings":{"diagnostics.runtime":false,"diagnostics.recordTape":"yes"}}"#,
            r#"{"settings":{"diagnostics.runtime":"1"}}"#,
            r#"{"settings":[1,2]}"#,
            "not json",
        ];
        for text in cases {
            for i in [runtime, tape] {
                let default = s.all()[i].def;
                s.set(i, default);
            }
            std::fs::write(&path, text).expect("written");
            s.load();
            let sw = Switches::parse(text.as_bytes());
            assert_eq!((sw.cpp, sw.record_tape), (s.get(runtime).i() == 1, s.get(tape).b()), "{text}");
        }
        s.set_path(Path::new(""));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn the_command_line_loses_the_user() {
        let var = |name: &str| match name {
            "USERPROFILE" => Some(OsString::from(r"C:\Users\Some.One")),
            "USERNAME" => Some(OsString::from("Some.One")),
            _ => None,
        };
        let wide = |s: &str| s.encode_utf16().collect::<Vec<u16>>();
        let line = r#""c:\users\SOME.one\java.exe" --user some.one -Dé=C:\USERS\some.one\x"#;
        assert_eq!(anonymous(&wide(line), var), r#""%USERPROFILE%\java.exe" --user %USERNAME% -Dé=%USERPROFILE%\x"#);
        // A name of one character, or none, is not looked for.
        assert_eq!(anonymous(&wide("a b"), |_| Some(OsString::from("a"))), "a b");
        assert_eq!(anonymous(&wide("a b"), |_| None), "a b");
        assert_eq!(anonymous(&[0xD800, 0x41], |_| None), "\u{fffd}A");
    }

    #[test]
    fn the_header_is_what_the_platform_wrote() {
        let h = tape_header("10.0.1", r#"a "b""#, Some(b"{\"x\":\t\xc3\xa9}\r\n"));
        let head = format!(r#"{{"vigil":"{VERSION}","build":"{BUILD_ID}","runtime":"rust","os":"10.0.1","#);
        assert_eq!(h, head.clone() + r#""commandLine":"a \"b\"","config":"{\"x\":\té}\r\n"}"#);
        assert_eq!(tape_header("10.0.1", "c", None), head + r#""commandLine":"c"}"#);
    }
}
