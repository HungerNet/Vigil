//! Shared by the suites (detection, validation, records), the property tests and the
//! fixture tests:
//!
//! * [`Expect`] / `expect!` — every expectation is counted, a failing one is reported and the test goes on;
//!   [`Expect::finish`] fails the test if any failed;
//! * `sim` — the simulated world feeding an engine. The simulator, the
//!   C++ tests' random numbers and the stand-in for the settings registry are `vigil-testgen`'s, which
//!   the session generators use too;
//! * [`TempFile`] / [`temp_dir`] — files under `%TEMP%` removed afterwards.
#![allow(dead_code, unused_macros)]

pub mod duel;
pub mod outcomes;
pub mod sim;

use std::path::{Path, PathBuf};

/// `EXPECT(cond, fmt, ...)`.
macro_rules! expect {
    ($x:expr, $cond:expr, $($fmt:tt)+) => {
        $x.check($cond, || format!($($fmt)+))
    };
}

/// The expectations of one test.
#[derive(Debug)]
pub struct Expect {
    name: &'static str,
    count: usize,
    failures: Vec<String>,
}

impl Expect {
    /// `name` is what the test is about.
    pub fn new(name: &'static str) -> Expect {
        Expect { name, count: 0, failures: Vec::new() }
    }

    #[track_caller]
    pub fn check(&mut self, cond: bool, message: impl FnOnce() -> String) {
        self.count += 1;
        if !cond {
            let at = std::panic::Location::caller();
            let line = format!("{}:{}  - {}", at.file(), at.line(), message());
            println!("    FAIL {line}");
            self.failures.push(line);
        }
    }

    pub fn count(&self) -> usize {
        self.count
    }
    pub fn failed(&self) -> usize {
        self.failures.len()
    }

    /// Fails the test if an expectation failed.
    pub fn finish(self) {
        assert!(
            self.failures.is_empty(),
            "{}: {} of {} expectations failed",
            self.name,
            self.failures.len(),
            self.count
        );
    }
}

pub fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

pub fn temp_root() -> PathBuf {
    std::env::var_os("TEMP").map(PathBuf::from).unwrap_or_else(std::env::temp_dir)
}

/// `TempFile`: a path under %TEMP% (with the process id, so parallel test binaries never share
/// one), removed before use and when dropped.
pub struct TempFile {
    pub path: PathBuf,
}

impl TempFile {
    pub fn new(name: &str) -> TempFile {
        let path = temp_root().join(format!("vigil-rs-{}-{name}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        TempFile { path }
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
        let mut tmp = self.path.as_os_str().to_owned();
        tmp.push(".tmp");
        let _ = std::fs::remove_file(PathBuf::from(tmp));
    }
}

/// Only the others are analyzed, as when the two switches of "Who is analyzed" are off.
pub fn judge_others_only(e: &mut vigil_detection::engine::Engine) {
    let mut c = e.config().clone();
    for key in [&b"general.judge.self"[..], b"general.judge.teammates"] {
        c.values[e.schema().find(key).unwrap()] = 0.0;
    }
    assert!(e.set_config(&c));
}

/// `tempDir`: an empty directory under %TEMP%.
pub fn temp_dir(name: &str) -> PathBuf {
    let p = temp_root().join(format!("vigil-rs-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    let _ = std::fs::create_dir_all(&p);
    p
}

pub fn read_all(p: &Path) -> Vec<u8> {
    std::fs::read(p).unwrap_or_default()
}

pub fn write_all(p: &Path, bytes: &[u8]) {
    std::fs::write(p, bytes).expect("write");
}

/// Line endings of committed text fixtures depend on the checkout; compare content.
pub fn without_cr(b: &[u8]) -> Vec<u8> {
    b.iter().copied().filter(|&c| c != b'\r').collect()
}
