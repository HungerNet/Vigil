//! Shared by the mirrored C++ `ui_logic` suite and the fixture tests (P7B_PLAN.md V3, V4):
//! [`Expect`] / `expect!` — `EXPECT` of tests/test_framework.h, as in `vigil-detection`'s and
//! `vigil-services`' tests: every expectation is counted, a failing one is reported and the test
//! continues; [`Expect::finish`] prints `expectations <n> <C++ test name>` and the (empty) frame digest
//! for tools/ci/test_parity.py.
#![allow(dead_code, unused_macros)]

use std::path::{Path, PathBuf};

/// `EXPECT(cond, fmt, ...)`.
macro_rules! expect {
    ($x:expr, $cond:expr, $($fmt:tt)+) => {
        $x.check($cond, || format!($($fmt)+))
    };
}

/// The expectations of one mirrored test.
#[derive(Debug)]
pub struct Expect {
    name: &'static str,
    count: usize,
    failures: Vec<String>,
}

impl Expect {
    /// `name` is the C++ test's name, exactly.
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

    /// Prints the count and the frame digest (the toolkit feeds no frames: the FNV offset, 0) and
    /// fails the test on any failed expectation.
    pub fn finish(self) {
        println!("expectations {} {}", self.count, self.name);
        println!("frames 14650fb0739d0383 0 {}", self.name);
        if !self.failures.is_empty() {
            println!("failed {} {}", self.failures.len(), self.name);
        }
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

/// A committed text fixture with `\r` removed (the index holds some files with CRLF line endings).
pub fn fixture(rel: &str) -> String {
    let path = repo().join(rel);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    text.replace('\r', "")
}
