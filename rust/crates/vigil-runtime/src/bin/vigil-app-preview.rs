//! vigil-app-preview: Vigil's interface outside of the game, in a window or as pictures. The window and the drawing are Windows' own, so it is
//! a program for Windows only; elsewhere it says so and ends as a skipped test (77).

#[cfg(windows)]
#[path = "vigil-app-preview/windows.rs"]
mod windows;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    windows::main()
}

#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    eprintln!("vigil-app-preview runs on Windows only");
    std::process::ExitCode::from(77)
}
