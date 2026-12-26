//! The program is `windows/program.rs`. There is none for other systems (`vigil-inject` is theirs).
#![windows_subsystem = "windows"]

#[cfg(windows)]
#[path = "../windows/program.rs"]
mod program;

fn main() {
    #[cfg(windows)]
    program::main();
}
