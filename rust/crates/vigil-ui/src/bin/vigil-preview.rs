//! vigil-preview: draws the gallery's scenes for the tests. It uses the graphics card through Windows' own OpenGL, so it is a
//! program for Windows only; elsewhere it says so and ends as a skipped test (77).

#[cfg(windows)]
#[path = "vigil-preview/windows.rs"]
mod windows;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    windows::main()
}

#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    eprintln!("vigil-preview draws on Windows only");
    std::process::ExitCode::from(77)
}
