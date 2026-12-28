//! Shared by the `features` suite and the fixture tests: [`Expect`] / `expect!`. Every expectation is counted; a failing one
//! is reported and the test goes on, so one run shows all of them.
#![allow(dead_code, unused_macros)]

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
