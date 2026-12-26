//! The program is `windows/harness.rs`. There is none for other systems (`vigil-inject` is theirs).

#[cfg(windows)]
#[path = "../windows/harness.rs"]
mod harness;

fn main() {
    #[cfg(windows)]
    harness::main();
}
