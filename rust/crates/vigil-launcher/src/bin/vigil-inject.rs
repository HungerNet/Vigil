//! Vigil Inject for Linux and macOS (docs/plans/INJECT_LINUX_MACOS.md): `Vigil.exe`'s window, questions and icon, with Java's own way into the
//! game. The program is `unix/program.rs`.

#[cfg(unix)]
#[path = "../unix/program.rs"]
mod program;

fn main() {
    #[cfg(unix)]
    program::main();
    #[cfg(not(unix))]
    eprintln!("On Windows it is Vigil.exe that connects to the game.");
}
