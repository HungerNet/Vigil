//! The kernel objects of the handshake — hand-written bindings, the only module of `vigil-handshake` with `unsafe`
//! code: named mutexes, events and shared blocks. Functions that take only values are declared `safe`.
#![allow(unsafe_code)]
#![allow(non_snake_case)]

use std::ffi::c_void;

/// A Win32 handle or pointer-sized value; 0 = none.
pub type Handle = isize;
pub const INVALID_HANDLE_VALUE: Handle = -1;

const ERROR_ALREADY_EXISTS: u32 = 183;
const EVENT_MODIFY_STATE: u32 = 0x0002;
const FILE_MAP_READ: u32 = 0x0004;
const FILE_MAP_WRITE: u32 = 0x0002;
const PAGE_READWRITE: u32 = 0x04;

// SAFETY: the documented kernel32.dll exports with their C signatures.
#[link(name = "kernel32")]
unsafe extern "system" {
    pub safe fn GetCurrentProcessId() -> u32;
    pub safe fn SetEvent(event: Handle) -> i32;
    safe fn GetLastError() -> u32;
    safe fn CloseHandle(h: Handle) -> i32;
    safe fn MapViewOfFile(mapping: Handle, access: u32, hi: u32, lo: u32, n: usize) -> *mut c_void;
    fn UnmapViewOfFile(view: *const c_void) -> i32;
    fn CreateMutexW(attrs: *mut c_void, owned: i32, name: *const u16) -> Handle;
    fn CreateEventW(attrs: *mut c_void, manual: i32, initial: i32, name: *const u16) -> Handle;
    fn OpenEventW(access: u32, inherit: i32, name: *const u16) -> Handle;
    fn CreateFileMappingW(file: Handle, attrs: *mut c_void, protect: u32, hi: u32, lo: u32, name: *const u16)
    -> Handle;
    fn OpenFileMappingW(access: u32, inherit: i32, name: *const u16) -> Handle;
    safe fn WaitForSingleObject(h: Handle, ms: u32) -> u32;
}

/// A handle closed when dropped.
#[derive(Debug)]
pub struct OwnedHandle(pub Handle);

impl OwnedHandle {
    pub fn get(&self) -> Handle {
        self.0
    }
    pub fn is_valid(&self) -> bool {
        self.0 != 0 && self.0 != INVALID_HANDLE_VALUE
    }
    /// Never closes it: the object lives as long as the process.
    pub fn keep(self) {
        std::mem::forget(self);
    }
}

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if self.is_valid() {
            CloseHandle(self.0);
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// `CreateMutexW`, not owned; and whether it existed already.
pub fn create_mutex(name: &str) -> (OwnedHandle, bool) {
    let w = wide(name);
    // SAFETY: `w` is NUL-terminated and outlives the call.
    let h = unsafe { CreateMutexW(std::ptr::null_mut(), 0, w.as_ptr()) };
    let existed = GetLastError() == ERROR_ALREADY_EXISTS;
    (OwnedHandle(h), h != 0 && existed)
}

/// `CreateEventW(nullptr, TRUE, FALSE, name)`: a manual-reset event, 0 on failure.
pub fn create_event(name: &str) -> OwnedHandle {
    let w = wide(name);
    // SAFETY: as above.
    OwnedHandle(unsafe { CreateEventW(std::ptr::null_mut(), 1, 0, w.as_ptr()) })
}

/// An existing event, to set it.
pub fn open_event(name: &str) -> OwnedHandle {
    let w = wide(name);
    // SAFETY: as above.
    OwnedHandle(unsafe { OpenEventW(EVENT_MODIFY_STATE, 0, w.as_ptr()) })
}

/// A pagefile-backed shared block of `size` bytes named `name`, 0 on failure.
pub fn create_mapping(name: &str, size: u32) -> OwnedHandle {
    let w = wide(name);
    // SAFETY: as above; INVALID_HANDLE_VALUE asks for the paging file.
    OwnedHandle(unsafe {
        CreateFileMappingW(INVALID_HANDLE_VALUE, std::ptr::null_mut(), PAGE_READWRITE, 0, size, w.as_ptr())
    })
}

/// An existing shared block, for reading or for writing.
pub fn open_mapping(name: &str, write: bool) -> OwnedHandle {
    let w = wide(name);
    // SAFETY: as above.
    OwnedHandle(unsafe { OpenFileMappingW(if write { FILE_MAP_WRITE } else { FILE_MAP_READ }, 0, w.as_ptr()) })
}

/// Copies the first `n` bytes of a mapping; None when it cannot be mapped.
pub fn read_mapping(mapping: Handle, n: usize) -> Option<Vec<u8>> {
    let view = MapViewOfFile(mapping, FILE_MAP_READ, 0, 0, n);
    if view.is_null() {
        return None;
    }
    // SAFETY: the view covers `n` readable bytes until it is unmapped below.
    let out = unsafe { std::slice::from_raw_parts(view.cast::<u8>(), n) }.to_vec();
    // SAFETY: `view` was returned by MapViewOfFile.
    unsafe { UnmapViewOfFile(view) };
    Some(out)
}

/// Writes `bytes` (at most the block's size) at the start of a mapping.
pub fn write_mapping(mapping: Handle, bytes: &[u8]) -> bool {
    let view = MapViewOfFile(mapping, FILE_MAP_WRITE, 0, 0, bytes.len());
    if view.is_null() {
        return false;
    }
    // SAFETY: the view covers `bytes.len()` writable bytes; the regions do not overlap; it is unmapped once.
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), view.cast::<u8>(), bytes.len());
        UnmapViewOfFile(view);
    }
    true
}

/// Whether the event is set, without waiting.
pub fn is_set(event: &OwnedHandle) -> bool {
    WaitForSingleObject(event.get(), 0) == 0
}
