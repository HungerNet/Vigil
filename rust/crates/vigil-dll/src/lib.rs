//! `Vigil.dll`, as `Vigil.exe` loads it into the game (docs/ARCHITECTURE.md). [`DllMain`] starts one thread;
//! everything else happens on it (`vigil_platform::bootstrap`) and in the hooks it installs. `join` connects the
//! platform with the runtime.
//!
//! The crate's `unsafe` code is in this file.
#![allow(unsafe_code)]
#![allow(non_snake_case)]

mod join;

use std::ffi::{OsString, c_void};
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use vigil_platform::bootstrap::{self, End};
use vigil_runtime::ui_host::{BUILD_ID, VERSION};

const DLL_PROCESS_ATTACH: u32 = 1;

// SAFETY: the documented kernel32.dll exports with their C signatures.
#[link(name = "kernel32")]
unsafe extern "system" {
    safe fn DisableThreadLibraryCalls(module: isize) -> i32;
    fn CreateThread(
        attributes: *const c_void,
        stack: usize,
        start: extern "system" fn(isize) -> u32,
        parameter: isize,
        flags: u32,
        id: *mut u32,
    ) -> isize;
    safe fn CloseHandle(handle: isize) -> i32;
    fn GetModuleFileNameW(module: isize, out: *mut u16, n: u32) -> u32;
    fn FreeLibraryAndExitThread(module: isize, code: u32) -> !;
}

/// Runs under the loader lock: two system calls, no allocation, no lock, nothing that can panic (P10_PLAN.md D5).
#[unsafe(no_mangle)]
extern "system" fn DllMain(module: isize, reason: u32, _: *mut c_void) -> i32 {
    if reason == DLL_PROCESS_ATTACH {
        DisableThreadLibraryCalls(module);
        // SAFETY: `main_thread` has a thread's signature, and the DLL stays loaded while it runs: only the thread
        // itself unloads it.
        let thread = unsafe { CreateThread(std::ptr::null(), 0, main_thread, module, 0, std::ptr::null_mut()) };
        if thread != 0 {
            CloseHandle(thread);
        }
    }
    1
}

extern "system" fn main_thread(module: isize) -> u32 {
    let run = || bootstrap::run(&join::Joined, &path_of(module), VERSION, BUILD_ID);
    match std::panic::catch_unwind(run) {
        // SAFETY: this thread's own module; nothing of it runs any more, and no hook leads to it (`End::Unload`).
        Ok(End::Unload) => unsafe { FreeLibraryAndExitThread(module, 1) },
        Ok(End::Stay) => 1,
        Err(_) => {
            vigil_handshake::signal_launcher("Failed"); // no hook may be there yet, and the launcher would wait
            1
        }
    }
}

/// The DLL's own path.
fn path_of(module: isize) -> PathBuf {
    let mut buf = vec![0u16; 260];
    loop {
        // SAFETY: `buf` is writable for its length.
        let n = unsafe { GetModuleFileNameW(module, buf.as_mut_ptr(), buf.len() as u32) } as usize;
        if n < buf.len() || buf.len() > 0x8000 {
            return OsString::from_wide(&buf[..n.min(buf.len())]).into();
        }
        buf.resize(buf.len() * 2, 0);
    }
}
