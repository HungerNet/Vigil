//! The C library's calls that Rust's own has none for.
#![allow(unsafe_code)]

pub use vigil_handshake::unix::user;

const SIGQUIT: i32 = 3;

unsafe extern "C" {
    fn kill(pid: i32, signal: i32) -> i32;
}

/// Whether this process runs, and is not one that has ended and only waits to be taken note of.
pub fn is_alive(pid: u32) -> bool {
    #[cfg(target_os = "linux")]
    {
        let state = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
        !matches!(state.rsplit(')').next().map(str::trim_start), None | Some("")) && !state.contains(") Z")
    }
    #[cfg(not(target_os = "linux"))]
    // SAFETY: signal 0 asks and does nothing.
    i32::try_from(pid).is_ok_and(|pid| pid > 0 && unsafe { kill(pid, 0) } == 0)
}

/// What asks a Java to open its socket. A program that is not prepared for it ends of it: [`crate::attach`] looks before it calls this.
pub fn ask_java(pid: u32) -> bool {
    // SAFETY: a process number and a signal; nothing of ours is handed over.
    i32::try_from(pid).is_ok_and(|pid| pid > 1 && unsafe { kill(pid, SIGQUIT) } == 0)
}
