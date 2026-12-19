//! The launcher's half of the version handshake (ported from src/platform/runtime_guard.cpp, which keeps
//! only the runtime's half since the P8 completion; the C++ names below are of the removed launcher half): the runtime a game already holds, the failure channel, version resources. The kernel
//! object names and the shared blocks are the runtime's: `Local\Vigil.<kind>.<pid>`, "version\nbuild\n"
//! in 256 bytes, a reason of at most 511 bytes in 512.

use crate::sys;
use std::path::Path;

const INFO_SIZE: usize = 256;
const REASON_SIZE: usize = 512;

/// `objectName(kind, pid)`.
pub fn object_name(kind: &str, pid: u32) -> String {
    format!("Local\\Vigil.{kind}.{pid}")
}

/// A runtime's version, build and file (`RuntimeInfo`); strings as the C++ launcher holds them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RuntimeInfo {
    pub version: String,
    pub build: String,
    pub path: String,
}

impl RuntimeInfo {
    pub fn known(&self) -> bool {
        !self.version.is_empty()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuntimeMatch {
    Same,
    OtherVersion,
    OtherBuild,
    Unknown,
}

fn strnlen(b: &[u8]) -> &[u8] {
    &b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())]
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

/// `parseInfo`: fills `out` as far as the block goes; true when it names a version.
fn parse_info(block: &[u8], out: &mut RuntimeInfo) -> bool {
    let t = strnlen(&block[..block.len().min(INFO_SIZE)]);
    let Some(a) = t.iter().position(|&c| c == b'\n') else { return false };
    out.version = text(&t[..a]);
    let rest = &t[a + 1..];
    let b = rest.iter().position(|&c| c == b'\n').unwrap_or(rest.len());
    out.build = text(&rest[..b]);
    !out.version.is_empty()
}

/// `readModuleVersion`: ProductVersion and VigilBuild of a PE file (040904b0); sets `out` and returns
/// whether a version was found.
pub fn read_module_version(path: &Path, out: &mut RuntimeInfo) -> bool {
    let Some(block) = sys::file_version_info(path) else { return false };
    let query = |key: &str| {
        sys::version_string(&block, &format!("\\StringFileInfo\\040904b0\\{key}"))
            .map(|w| sys::narrow(&w))
            .unwrap_or_default()
    };
    out.version = query("ProductVersion");
    out.build = query("VigilBuild");
    out.path = sys::narrow(&sys::wide_path(path));
    !out.version.is_empty()
}

fn eq_ignore_ascii_case16(a: &[u16], b: &str) -> bool {
    let b: Vec<u16> = b.encode_utf16().collect();
    a.len() == b.len()
        && a.iter().zip(&b).all(|(&x, &y)| {
            let l = |c: u16| if (b'A' as u16..=b'Z' as u16).contains(&c) { c + 32 } else { c };
            l(x) == l(y)
        })
}

/// The module names a Vigil runtime is loaded under: `Vigil.dll`, or `Vigil-*.dll` longer than 10
/// characters (`_wcsicmp`/`_wcsnicmp`, case-insensitive).
pub fn is_runtime_module(name: &[u16]) -> bool {
    eq_ignore_ascii_case16(name, "Vigil.dll")
        || (name.len() > 10
            && eq_ignore_ascii_case16(&name[..6], "Vigil-")
            && eq_ignore_ascii_case16(&name[name.len() - 4..], ".dll"))
}

/// `findRunningRuntime`: the runtime `pid` holds, from its published block, else (runtimes before
/// 1.0-dev.9) from a loaded Vigil module's version resource or file name.
pub fn find_running_runtime(pid: u32) -> Option<RuntimeInfo> {
    let mut out = RuntimeInfo::default();
    let info = sys::open_mapping_read(&object_name("RuntimeInfo", pid));
    if info.is_valid() {
        let ok = sys::read_mapping(info.get(), INFO_SIZE).is_some_and(|b| parse_info(&b, &mut out));
        if ok {
            return Some(out);
        }
    }
    drop(info);
    let mut found = false;
    sys::modules_of(pid, |m| {
        if !is_runtime_module(&m.name) {
            return false;
        }
        found = true;
        if !read_module_version(&sys::path_of_wide(&m.path), &mut out) {
            // The version in the file name ("Vigil-1.0-dev.8.dll").
            let name = sys::narrow(&m.name);
            out.path = sys::narrow(&m.path);
            out.version = if name.len() > 10 && name.starts_with("Vigil-") {
                String::from_utf8_lossy(&name.as_bytes()[6..name.len() - 4]).into_owned()
            } else {
                "unknown".to_string()
            };
        }
        true
    })?;
    found.then_some(out)
}

/// `createFailureChannel`: the block the runtime writes why it failed into, emptied.
pub fn create_failure_channel(pid: u32) -> sys::OwnedHandle {
    let h = sys::create_mapping(&object_name("FailReason", pid), REASON_SIZE as u32);
    if h.is_valid() {
        sys::write_mapping(h.get(), &[0]);
    }
    h
}

/// `readFailureReason`: the reason the runtime gave, empty when none.
pub fn read_failure_reason(channel: &sys::OwnedHandle) -> String {
    if !channel.is_valid() {
        return String::new();
    }
    sys::read_mapping(channel.get(), REASON_SIZE).map(|b| text(strnlen(&b))).unwrap_or_default()
}

/// `compareRuntime`.
pub fn compare_runtime(running: &RuntimeInfo, version: &str, build: &str) -> RuntimeMatch {
    if !running.known() || running.version == "unknown" {
        return RuntimeMatch::Unknown;
    }
    if running.version != version {
        return RuntimeMatch::OtherVersion;
    }
    if !running.build.is_empty() && running.build != build {
        return RuntimeMatch::OtherBuild;
    }
    RuntimeMatch::Same
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn info_blocks_parse_as_the_runtime_writes_them() {
        let mut i = RuntimeInfo::default();
        assert!(parse_info(b"1.0-dev.30\nabc.123\n\0\0", &mut i));
        assert_eq!((i.version.as_str(), i.build.as_str()), ("1.0-dev.30", "abc.123"));
        let mut i = RuntimeInfo::default();
        assert!(parse_info(b"1.0\nbuild-without-newline", &mut i));
        assert_eq!(i.build, "build-without-newline");
        assert!(!parse_info(b"no newline", &mut RuntimeInfo::default()));
        assert!(!parse_info(b"\nbuild\n", &mut RuntimeInfo::default()));
        assert!(!parse_info(b"\0\n", &mut RuntimeInfo::default()));
    }

    #[test]
    fn runtime_module_names() {
        for yes in ["Vigil.dll", "vigil.DLL", "Vigil-1.0-dev.8.dll", "VIGIL-x123.Dll", "Vigil-1.dll"] {
            assert!(is_runtime_module(&w(yes)), "{yes}");
        }
        for no in ["Vigil-.dll", "Vigilx.dll", "Vigil-1.0.exe", "lwjgl.dll", "Vigil.dll.bak", "Vigil-1234.dl"] {
            assert!(!is_runtime_module(&w(no)), "{no}");
        }
    }

    #[test]
    fn compare_follows_the_cpp_rules() {
        let r = |v: &str, b: &str| RuntimeInfo { version: v.into(), build: b.into(), path: String::new() };
        assert_eq!(compare_runtime(&r("", ""), "1", "b"), RuntimeMatch::Unknown);
        assert_eq!(compare_runtime(&r("unknown", "b"), "1", "b"), RuntimeMatch::Unknown);
        assert_eq!(compare_runtime(&r("2", "b"), "1", "b"), RuntimeMatch::OtherVersion);
        assert_eq!(compare_runtime(&r("1", "c"), "1", "b"), RuntimeMatch::OtherBuild);
        assert_eq!(compare_runtime(&r("1", ""), "1", "b"), RuntimeMatch::Same);
        assert_eq!(compare_runtime(&r("1", "b"), "1", "b"), RuntimeMatch::Same);
    }
}
