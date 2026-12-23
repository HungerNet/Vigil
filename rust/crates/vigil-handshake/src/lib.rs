//! What `Vigil.exe` and `Vigil.dll` agree on (P10_PLAN.md D2; before P10 each side had its half, the runtime's in
//! C++). Three artifacts must be of one build: `Vigil.exe`, the `Vigil.dll` embedded in it, and the copy
//! extracted to `%LOCALAPPDATA%\Vigil\runtime`. A fourth may exist: a runtime an earlier launch loaded into
//! the game, possibly of another version (docs/RELEASE_PROCESS.md).
//!
//! The kernel objects are `Local\Vigil.<kind>.<pid>`, `<pid>` being the game's:
//!
//! | Kind | Made by | What |
//! |---|---|---|
//! | `Runtime` | the runtime | A mutex, held as long as the game lives: one Vigil runtime per game |
//! | `RuntimeInfo` | the runtime | A block of 256 bytes: "version\nbuild\n", "failed" or an empty line, "mod" when Java loaded it |
//! | `FailReason` | the launcher | A block of 512 bytes: the runtime writes why it could not start |
//! | `Ready`, `Failed` | the launcher | Events the runtime sets |
//!
//! **Names and sizes never change**: a launcher meets runtimes of other versions, and the reverse.

pub mod score;
pub mod sys;

use sys::OwnedHandle;

pub const INFO_SIZE: usize = 256;
pub const REASON_SIZE: usize = 512;
/// The library's file name when the Vigil mod had Java load it (java/mod/src/vigil/mod/Library.java).
pub const MOD_FILE: &str = "Vigil-mod.dll";

/// Whether this is the library as the mod loads it.
pub fn is_the_mods(dll: &std::path::Path) -> bool {
    dll.file_name().is_some_and(|name| name.eq_ignore_ascii_case(MOD_FILE))
}

pub fn object_name(kind: &str, pid: u32) -> String {
    format!("Local\\Vigil.{kind}.{pid}")
}

/// A runtime: what it published, or what its file says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RuntimeInfo {
    /// "1.0-dev.9"
    pub version: String,
    /// "<commit>.<time>", empty for runtimes older than 1.0-dev.9.
    pub build: String,
    /// Its file, when it was found as a loaded module.
    pub path: String,
    /// It claimed the game and then could not start (since 1.0-dev.36).
    pub failed: bool,
    /// The Vigil mod loaded it (docs/plans/MOD.md).
    pub by_mod: bool,
}

impl RuntimeInfo {
    pub fn known(&self) -> bool {
        !self.version.is_empty()
    }
}

/// A running runtime against this launcher's own version and build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuntimeMatch {
    Same,
    OtherVersion,
    OtherBuild,
    Unknown,
}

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

fn until_nul(b: &[u8]) -> &[u8] {
    &b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())]
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

/// `parts` one after another in a block of `N` bytes, cut so that it ends with a NUL.
fn block<const N: usize>(parts: &[&[u8]]) -> [u8; N] {
    let mut out = [0; N];
    for (to, &from) in out[..N - 1].iter_mut().zip(parts.iter().copied().flatten()) {
        *to = from;
    }
    out
}

/// The `RuntimeInfo` block. Launchers up to 1.0-dev.35 read its first two lines and nothing after them, those before the mod
/// the first three.
pub fn info_block(version: &str, build: &str, failed: bool, by_mod: bool) -> [u8; INFO_SIZE] {
    let state: &[u8] = match (failed, by_mod) {
        (false, false) => b"",
        (true, false) => b"failed\n",
        (false, true) => b"\nmod\n",
        (true, true) => b"failed\nmod\n",
    };
    block(&[version.as_bytes(), b"\n", build.as_bytes(), b"\n", state])
}

/// Reads a `RuntimeInfo` block into `out`, as far as the block goes; true when it names a version.
pub fn parse_info(block: &[u8], out: &mut RuntimeInfo) -> bool {
    let t = until_nul(&block[..block.len().min(INFO_SIZE)]);
    let mut lines = t.split(|&c| c == b'\n');
    let (first, rest) = (lines.next().unwrap_or_default(), lines.next());
    let Some(build) = rest else { return false };
    out.version = text(first);
    out.build = text(build);
    out.failed = lines.next() == Some(b"failed");
    out.by_mod = lines.next() == Some(b"mod");
    out.known()
}

/// What a runtime in the process `pid` published about itself.
pub fn published_by(pid: u32) -> Option<RuntimeInfo> {
    let info = sys::open_mapping(&object_name("RuntimeInfo", pid), false);
    let mut out = RuntimeInfo::default();
    let known = info.is_valid() && sys::read_mapping(info.get(), INFO_SIZE).is_some_and(|b| parse_info(&b, &mut out));
    known.then_some(out)
}

// ── The launcher's half ──────────────────────────────────────────────────────────────────────

/// The block the runtime writes why it failed into, emptied.
pub fn create_failure_channel(pid: u32) -> OwnedHandle {
    let h = sys::create_mapping(&object_name("FailReason", pid), REASON_SIZE as u32);
    if h.is_valid() {
        sys::write_mapping(h.get(), &[0]);
    }
    h
}

/// The reason the runtime gave, empty when none.
pub fn read_failure_reason(channel: &OwnedHandle) -> String {
    if !channel.is_valid() {
        return String::new();
    }
    sys::read_mapping(channel.get(), REASON_SIZE).map(|b| text(until_nul(&b))).unwrap_or_default()
}

fn eq_ignore_ascii_case16(a: &[u16], b: &str) -> bool {
    let lower = |c: u16| if (b'A' as u16..=b'Z' as u16).contains(&c) { c + 32 } else { c };
    a.len() == b.len() && a.iter().zip(b.encode_utf16()).all(|(&x, y)| lower(x) == lower(y))
}

/// The module names a Vigil runtime is loaded under: `Vigil.dll`, or `Vigil-*.dll` longer than 10 characters,
/// whatever the case.
pub fn is_runtime_module(name: &[u16]) -> bool {
    eq_ignore_ascii_case16(name, "Vigil.dll")
        || (name.len() > 10
            && eq_ignore_ascii_case16(&name[..6], "Vigil-")
            && eq_ignore_ascii_case16(&name[name.len() - 4..], ".dll"))
}

// ── The runtime's half ───────────────────────────────────────────────────────────────────────

/// This process's claim to be the game with a Vigil runtime. Windows gives the two objects back when the process
/// ends, not before: a second runtime would hook the same window twice.
#[derive(Debug)]
pub struct Claim {
    info: OwnedHandle,
    version: String,
    build: String,
    by_mod: bool,
}

impl Claim {
    /// Claims this process and publishes `version` and `build`, and whether the mod loaded this runtime. When another
    /// runtime holds it: what that one published, if anything. When Windows gives no mutex, nothing can be told, and that
    /// never blocks a start.
    pub fn take(version: &str, build: &str, by_mod: bool) -> Result<Claim, RuntimeInfo> {
        let pid = sys::GetCurrentProcessId();
        let claim = |info| Claim { info, version: version.into(), build: build.into(), by_mod };
        let (mutex, existed) = sys::create_mutex(&object_name("Runtime", pid));
        if !mutex.is_valid() {
            return Ok(claim(OwnedHandle(0)));
        }
        if existed {
            return Err(published_by(pid).unwrap_or_default());
        }
        mutex.keep();
        let claim = claim(sys::create_mapping(&object_name("RuntimeInfo", pid), INFO_SIZE as u32));
        claim.publish(false);
        Ok(claim)
    }

    fn publish(&self, failed: bool) {
        if self.info.is_valid() {
            sys::write_mapping(self.info.get(), &info_block(&self.version, &self.build, failed, self.by_mod));
        }
    }

    /// The runtime could not start: a later launch must say so instead of "Vigil is already running".
    pub fn failed(&self) {
        self.publish(true);
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        std::mem::replace(&mut self.info, OwnedHandle(0)).keep();
    }
}

/// Writes a short reason into the launcher's failure channel, when a launcher made one for `pid`.
pub fn publish_failure_reason(pid: u32, reason: &str) {
    let channel = sys::open_mapping(&object_name("FailReason", pid), true);
    if channel.is_valid() {
        sys::write_mapping(channel.get(), &block::<REASON_SIZE>(&[reason.as_bytes()]));
    }
}

/// Sets the launcher's event `kind` of this process: "Ready" once Vigil runs, "Failed" when it gives up. False when
/// no launcher waits (the DLL was loaded by hand).
pub fn signal_launcher(kind: &str) -> bool {
    let event = sys::open_event(&object_name(kind, sys::GetCurrentProcessId()));
    event.is_valid() && {
        sys::SetEvent(event.get());
        true
    }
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
        assert_eq!((i.version.as_str(), i.build.as_str(), i.failed), ("1.0-dev.30", "abc.123", false));
        let mut i = RuntimeInfo::default();
        assert!(parse_info(b"1.0\nbuild-without-newline", &mut i));
        assert_eq!(i.build, "build-without-newline");
        for no in [&b"no newline"[..], b"\nbuild\n", b"\0\n", b""] {
            assert!(!parse_info(no, &mut RuntimeInfo::default()), "{no:?}");
        }
        for (failed, by_mod) in [(false, false), (true, false), (false, true), (true, true)] {
            let mut i = RuntimeInfo::default();
            assert!(parse_info(&info_block("1.0-dev.36", "abc.1", failed, by_mod), &mut i));
            assert_eq!((i.version.as_str(), i.build.as_str()), ("1.0-dev.36", "abc.1"));
            assert_eq!((i.failed, i.by_mod), (failed, by_mod));
        }
    }

    /// The mod's Java part gives the file the name by which the library knows it.
    #[test]
    fn the_mods_file_has_the_name_that_is_looked_for() {
        let java = include_str!("../../../../java/mod/src/vigil/mod/Library.java");
        assert!(java.contains(&format!("Vigil.dll\", \"{MOD_FILE}\"}},")));
        assert!(is_runtime_module(&w(MOD_FILE)), "an older launcher finds it among the game's modules");
        let is = |path: &str| is_the_mods(std::path::Path::new(path));
        assert!(is(r"C:\Users\x\AppData\Local\Vigil\mod\0123456789abcdef\vigil-MOD.dll"));
        assert!(
            !is(r"C:\Users\x\AppData\Local\Vigil\runtime\Vigil.dll") && !is(r"C:\Vigil-mod.dll\Vigil.dll") && !is("")
        );
    }

    /// The bytes C++'s `snprintf(view, 256, "%s\n%s\n", version, build)` left, which older launchers read.
    #[test]
    fn a_block_is_what_the_cpp_runtime_wrote() {
        let b = info_block("1.0-dev.35", "d525242afb.20261223011500", false, false);
        let wrote = b"1.0-dev.35\nd525242afb.20261223011500\n";
        assert_eq!(&b[..wrote.len()], wrote);
        assert!(b[wrote.len()..].iter().all(|&c| c == 0));
        let long = info_block(&"v".repeat(300), "b", true, true);
        assert!(long[..255].iter().all(|&c| c == b'v') && long[255] == 0, "cut, and still ended");
        let reason = block::<REASON_SIZE>(&["r".repeat(600).as_bytes()]);
        assert_eq!(until_nul(&reason).len(), 511);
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
        let r = |v: &str, b: &str| RuntimeInfo { version: v.into(), build: b.into(), ..RuntimeInfo::default() };
        assert_eq!(compare_runtime(&r("", ""), "1", "b"), RuntimeMatch::Unknown);
        assert_eq!(compare_runtime(&r("unknown", "b"), "1", "b"), RuntimeMatch::Unknown);
        assert_eq!(compare_runtime(&r("2", "b"), "1", "b"), RuntimeMatch::OtherVersion);
        assert_eq!(compare_runtime(&r("1", "c"), "1", "b"), RuntimeMatch::OtherBuild);
        assert_eq!(compare_runtime(&r("1", ""), "1", "b"), RuntimeMatch::Same);
        assert_eq!(compare_runtime(&r("1", "b"), "1", "b"), RuntimeMatch::Same);
    }

    /// Both halves in one process: the whole handshake of a start that works, one that is refused, and one that
    /// fails. One test, because the claim is the process's.
    #[test]
    fn the_two_halves_understand_each_other() {
        let pid = sys::GetCurrentProcessId();
        assert_eq!(published_by(pid), None);
        assert!(!signal_launcher("Ready"), "no launcher waits");
        let ready = sys::create_event(&object_name("Ready", pid));
        assert!(signal_launcher("Ready") && sys::is_set(&ready));

        let claim = Claim::take("1.0-dev.36", "abc.1", true).expect("the first claim");
        let running = published_by(pid).expect("published");
        assert!(running.by_mod);
        assert_eq!((running.version.as_str(), running.build.as_str(), running.failed), ("1.0-dev.36", "abc.1", false));
        assert_eq!(Claim::take("1.0-dev.37", "def.2", false).expect_err("refused"), running);

        publish_failure_reason(pid, "nobody reads this");
        let channel = create_failure_channel(pid);
        assert_eq!(read_failure_reason(&channel), "");
        publish_failure_reason(pid, "Vigil 1.0-dev.36 is already running");
        assert_eq!(read_failure_reason(&channel), "Vigil 1.0-dev.36 is already running");

        claim.failed();
        assert!(published_by(pid).is_some_and(|r| r.failed && r.by_mod), "still published");
        drop(claim);
        assert!(
            Claim::take("1.0-dev.36", "abc.1", false).is_err_and(|r| r.failed),
            "held as long as the process lives"
        );
    }
}
