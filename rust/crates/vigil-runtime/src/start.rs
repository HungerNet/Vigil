//! What the bootstrap thread does before the claim: the data folder, the log and its
//! first line, the runtime tape.

use crate::game::failure::{self, entry};
use crate::ui_host::{BUILD_ID, VERSION};
use crate::{log, paths, secrets, sys};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use vigil_formats::json::{self, Value};
use vigil_jni::record;

/// `diagnostics.recordTape` in config.json's text, read before the registry exists and with its rules: a boolean
/// from true/false or a number (non-zero). Missing or unreadable: off.
fn record_tape(config: &[u8]) -> bool {
    let Ok(root) = json::parse(config) else { return false };
    let mut on = false;
    for (key, v) in root.get("settings").members() {
        if key.as_slice() == b"diagnostics.recordTape" {
            if v.is_bool() {
                on = v.as_bool();
            } else if v.is_number() {
                on = v.as_number() != 0.0;
            }
        }
    }
    on
}

/// The key (Windows' number) that the player wants the mod to wait for, if any: before the registry exists, by its rules.
pub fn waits_for_key() -> Option<i32> {
    key_to_wait_for(&std::fs::read(data_dir().join("config.json")).ok()?)
}

/// Where Vigil keeps everything, before there is a runtime.
pub fn data_dir() -> PathBuf {
    paths::data_directory(&dll_dir())
}

fn key_to_wait_for(config: &[u8]) -> Option<i32> {
    let root = json::parse(config).ok()?;
    let of = |key: &str| root.get("settings").get(key);
    let key = of("ui.menuKey").as_number_or(f64::from(crate::declarations::VK_RSHIFT)) as i32;
    (of(crate::declarations::WAITS).as_bool() && (1..256).contains(&key)).then_some(key)
}

static DLL_DIR: OnceLock<PathBuf> = OnceLock::new();

/// The folder the DLL was loaded from, as [`start`] was given it.
pub fn dll_dir() -> PathBuf {
    DLL_DIR.get().cloned().unwrap_or_default()
}

/// Everything before the claim, for the DLL at `dll_path`; `install` puts the runtime over the platform. False when
/// that failed; the log and the tape (if asked for) run then.
pub fn start(dll_path: &Path, install: impl FnOnce() -> bool) -> bool {
    let dir = DLL_DIR.get_or_init(|| dll_path.parent().unwrap_or(Path::new("")).to_path_buf());
    let data = paths::data_directory(dir);
    let config = std::fs::read(data.join("config.json")).ok();
    log::init(&data.join("logs"));
    let mut line = format!("runtime {VERSION} (build {BUILD_ID}) loaded from ").into_bytes();
    line.extend_from_slice(&sys::ansi(dll_path));
    log::write(b"vigil", &line);
    // Without Windows the game itself brings keys and frames, which no tape can hold.
    if cfg!(windows) && config.as_deref().is_some_and(record_tape) {
        start_tape(&data, config.as_deref());
    }
    if failure::planted() == Some(entry::START) {
        panic!("planted by the probe");
    }
    install()
}

/// `startTape`: records the runtime tape from here, before the first JNI call (G11), to `<data>\tapes`,
/// capped at 10 minutes or 256 MB (the game continues).
fn start_tape(data: &Path, config: Option<&[u8]>) {
    let t = sys::local_time();
    let name =
        format!("{:04}{:02}{:02}-{:02}{:02}{:02}-rust.vtape", t.year, t.month, t.day, t.hour, t.minute, t.second);
    let path = data.join("tapes").join(name);
    let header = tape_header(
        &sys::os_build(),
        &anonymous(&secrets::command_line(&sys::command_line()), std::env::var_os),
        config,
    );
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

/// The header: the recording runtime and the initial config.json, which strict replay
/// starts from, without the user's key.
fn tape_header(os: &str, command_line: &str, config: Option<&[u8]>) -> String {
    let mut header = Value::object();
    header.set("vigil", Value::str(VERSION));
    header.set("build", Value::str(BUILD_ID));
    header.set("runtime", Value::str("rust"));
    header.set("savesAtClose", Value::str("yes"));
    header.set("contextEndsWithWorld", Value::str("yes"));
    header.set("knowsOtherNames", Value::str("yes"));
    header.set("knowsNoTeam", Value::str("yes"));
    header.set("newerChecks", Value::str("yes"));
    header.set("seesThrows", Value::str("yes"));
    header.set("settings", Value::str(crate::replay::SETTINGS.to_string()));
    header.set("os", Value::str(os));
    header.set("commandLine", Value::str(command_line));
    if let Some(text) = config {
        header.set("config", Value::str(secrets::config(text)));
    }
    json::write_string(&header, -1)
}

/// What says who the user is: their folder, then their name.
const USER: [&str; 2] = if cfg!(windows) { ["USERPROFILE", "USERNAME"] } else { ["HOME", "USER"] };

/// `anonymousCommandLine`: the command line with the user's folder and name removed.
fn anonymous(line: &[u16], var: impl Fn(&'static str) -> Option<OsString>) -> String {
    let mut line = line.to_vec();
    for name in USER {
        let value: Vec<u16> = var(name).map_or_else(Vec::new, |v| sys::wide(Path::new(&v)));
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

    /// The switch is what the registry reads from the same file.
    #[test]
    fn the_switch_follows_the_registry() {
        let mut s = Settings::new(b"test");
        register_runtime_settings(&mut s);
        let tape = s.all().iter().position(|x| x.key == "diagnostics.recordTape").expect("declared");
        let path = std::env::temp_dir().join(format!("vigil-switches-{}.json", std::process::id()));
        s.set_path(&path);
        let _serial = crate::log::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner()); // a load can log
        let cases = [
            r#"{"settings":{}}"#,
            r#"{"settings":{"diagnostics.runtime":1,"diagnostics.recordTape":true}}"#,
            r#"{"settings":{"diagnostics.recordTape":false}}"#,
            r#"{"settings":{"diagnostics.recordTape":0}}"#,
            r#"{"settings":{"diagnostics.recordTape":0.5}}"#,
            r#"{"settings":{"diagnostics.recordTape":-1}}"#,
            r#"{"settings":{"diagnostics.recordTape":"yes"}}"#,
            r#"{"settings":[1,2]}"#,
            "not json",
        ];
        for text in cases {
            let default = s.all()[tape].def;
            s.set(tape, default);
            std::fs::write(&path, text).expect("written");
            s.load();
            assert_eq!(record_tape(text.as_bytes()), s.get(tape).b(), "{text}");
        }
        s.set_path(Path::new(""));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn the_mod_waits_only_when_it_was_told_to() {
        for (config, key) in [
            ("", None),
            (r#"{"settings":{}}"#, None),
            (r#"{"settings":{"mod.waitsForKey":false,"ui.menuKey":45}}"#, None),
            (r#"{"settings":{"mod.waitsForKey":true}}"#, Some(0xA1)),
            (r#"{"settings":{"mod.waitsForKey":true,"ui.menuKey":45}}"#, Some(45)),
            (r#"{"settings":{"mod.waitsForKey":true,"ui.menuKey":0}}"#, None),
        ] {
            assert_eq!(key_to_wait_for(config.as_bytes()), key, "{config}");
        }
    }

    #[test]
    fn the_command_line_loses_the_user() {
        let var = |name: &str| {
            let i = USER.iter().position(|n| *n == name)?;
            Some(OsString::from([r"C:\Users\Some.One", "Some.One"][i]))
        };
        let wide = |s: &str| s.encode_utf16().collect::<Vec<u16>>();
        let line = r#""c:\users\SOME.one\java.exe" --user some.one -Dé=C:\USERS\some.one\x"#;
        let [folder, name] = USER;
        let without = format!(r#""%{folder}%\java.exe" --user %{name}% -Dé=%{folder}%\x"#);
        assert_eq!(anonymous(&wide(line), var), without);
        // A name of one character, or none, is not looked for.
        assert_eq!(anonymous(&wide("a b"), |_| Some(OsString::from("a"))), "a b");
        assert_eq!(anonymous(&wide("a b"), |_| None), "a b");
        assert_eq!(anonymous(&[0xD800, 0x41], |_| None), "\u{fffd}A");
    }

    #[test]
    fn a_start_writes_its_line_and_ignores_the_old_switch() {
        let _serial = crate::log::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let data = std::env::temp_dir().join(format!("vigil-start-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(&data).expect("a folder");
        crate::paths::set_override(Some(data.clone()));

        // A switch of 1.0-dev.34 that is gone.
        std::fs::write(data.join("config.json"), r#"{"settings":{"diagnostics.runtime":1}}"#).expect("written");
        assert!(!start(Path::new(r"C:\x\Vigil.dll"), || false), "the installation's answer");
        let log = std::fs::read_to_string(data.join("logs").join("vigil.log")).expect("a log");
        assert!(log.ends_with(") loaded from C:\\x\\Vigil.dll\n"), "{log}");
        assert!(!log.contains("drives"), "{log}");
        assert!(!data.join("tapes").exists());

        crate::log::init(Path::new(""));
        crate::paths::set_override(None);
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn the_header_is_what_the_platform_wrote() {
        let h = tape_header("10.0.1", r#"a "b""#, Some(b"{\"x\":\t\"\xc3\xa9\"}\r\n"));
        let head = format!(
            r#"{{"vigil":"{VERSION}","build":"{BUILD_ID}","runtime":"rust","savesAtClose":"yes","contextEndsWithWorld":"yes","knowsOtherNames":"yes","knowsNoTeam":"yes","newerChecks":"yes","seesThrows":"yes","settings":"{}","os":"10.0.1","#,
            crate::replay::SETTINGS
        );
        assert_eq!(h, head.clone() + r#""commandLine":"a \"b\"","config":"{\"x\":\t\"é\"}\r\n"}"#);
        assert_eq!(tape_header("10.0.1", "c", None), head + r#""commandLine":"c"}"#);
        let secret = br#"{"settings":{"identity.bordicKey":"5ecret"}}"#;
        assert!(!tape_header("10.0.1", "c", Some(secret)).contains("5ecret"));
    }
}
