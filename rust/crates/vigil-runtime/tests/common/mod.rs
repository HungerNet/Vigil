//! What the runtime's integration tests share: the repository's files, the golden trace and a temporary
//! folder of each test's own.

#![allow(dead_code)] // each test binary uses its part

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, Once};
use vigil_formats::trace::{self, WorldFrame};
use vigil_runtime::parts::engine::RustEngine;

/// A file of the repository.
pub fn repo(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").join(path)
}

/// `tests/traces/golden-arena.vtrace`.
pub fn golden() -> Vec<WorldFrame> {
    let bytes = std::fs::read(repo("tests/traces/golden-arena.vtrace")).expect("golden trace");
    trace::read(&bytes).expect("golden trace parses").frames
}

/// The log is process-wide: the tests of one binary that write to it run one at a time.
pub fn serial() -> MutexGuard<'static, ()> {
    static LOG: Mutex<()> = Mutex::new(());
    show_failures();
    LOG.lock().unwrap_or_else(|e| e.into_inner())
}

/// The library's panic hook, set with the first engine, keeps the message to itself: a failing test would not
/// say why. This one also prints it, into the test's own output.
fn show_failures() {
    static HOOK: Once = Once::new();
    HOOK.call_once(|| {
        assert!(RustEngine::default().create());
        let library = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            library(info);
            eprintln!("{info}");
        }));
    });
}

/// An empty temporary folder, removed with the value.
pub struct Dir(pub PathBuf);

impl Dir {
    pub fn new(name: &str) -> Dir {
        let dir = std::env::temp_dir().join(format!("vigil-runtime-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a temporary folder");
        Dir(dir)
    }
    pub fn text(&self, path: &str) -> String {
        String::from_utf8(std::fs::read(self.0.join(path)).unwrap_or_default()).expect("UTF-8")
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
