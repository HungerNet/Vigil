//! The C library's calls that Rust's own has none for.
#![allow(unsafe_code)]

const SIGQUIT: i32 = 3;

unsafe extern "C" {
    fn kill(pid: i32, signal: i32) -> i32;
    fn geteuid() -> u32;
    #[cfg(target_os = "macos")]
    fn confstr(name: i32, buffer: *mut u8, size: usize) -> usize;
}

/// Who runs this program.
pub fn user() -> u32 {
    // SAFETY: it only answers.
    unsafe { geteuid() }
}

/// What asks a Java to open its socket. A program that is not prepared for it ends of it: [`crate::attach`] looks before it calls this.
pub fn ask_java(pid: u32) -> bool {
    // SAFETY: a process number and a signal; nothing of ours is handed over.
    i32::try_from(pid).is_ok_and(|pid| pid > 1 && unsafe { kill(pid, SIGQUIT) } == 0)
}

/// Where Java keeps its socket on a Mac: a folder of the user's own.
#[cfg(target_os = "macos")]
pub fn temporary_folder() -> std::path::PathBuf {
    use std::os::unix::ffi::OsStringExt;
    const DARWIN_USER_TEMP_DIR: i32 = 65537;
    let mut buffer = vec![0u8; 1024];
    // SAFETY: the buffer and its size.
    let length = unsafe { confstr(DARWIN_USER_TEMP_DIR, buffer.as_mut_ptr(), buffer.len()) };
    if length == 0 || length > buffer.len() {
        return "/tmp".into();
    }
    buffer.truncate(length - 1);
    std::ffi::OsString::from_vec(buffer).into()
}
