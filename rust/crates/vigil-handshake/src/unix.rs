//! The C library's calls that the two halves need where there is no Windows.
#![allow(unsafe_code)]

unsafe extern "C" {
    safe fn geteuid() -> u32;
    #[cfg(target_os = "macos")]
    fn confstr(name: i32, buffer: *mut u8, size: usize) -> usize;
}

/// Who runs this program.
pub fn user() -> u32 {
    geteuid()
}

/// Where Java and its tools meet, seen from inside the game: the common folder, on a Mac one of the user's own.
pub fn meeting_folder() -> std::path::PathBuf {
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::ffi::OsStringExt;
        const DARWIN_USER_TEMP_DIR: i32 = 65537;
        let mut buffer = vec![0u8; 1024];
        // SAFETY: the buffer and its size.
        let length = unsafe { confstr(DARWIN_USER_TEMP_DIR, buffer.as_mut_ptr(), buffer.len()) };
        if length > 1 && length <= buffer.len() {
            buffer.truncate(length - 1);
            return std::ffi::OsString::from_vec(buffer).into();
        }
    }
    "/tmp".into()
}
