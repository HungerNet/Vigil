//! The current user's part of the registry (`HKEY_CURRENT_USER`): text and numbers. Vigil writes nowhere else.

use super::{Handle, narrow, wide};
use std::ffi::c_void;

const HKEY_CURRENT_USER: Handle = 0x8000_0001u32 as i32 as Handle;
const KEY_SET_VALUE: u32 = 0x0002;
const REG_SZ: u32 = 1;
const REG_DWORD: u32 = 4;
const RRF_RT_REG_SZ: u32 = 0x2;
const RRF_RT_REG_DWORD: u32 = 0x10;
const ERROR_FILE_NOT_FOUND: u32 = 2;
const ERROR_ACCESS_DENIED: u32 = 5;

// SAFETY: the documented advapi32.dll exports with their C signatures.
#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegCreateKeyExW(
        key: Handle,
        sub: *const u16,
        reserved: u32,
        class: *const u16,
        options: u32,
        access: u32,
        security: *const c_void,
        out: *mut Handle,
        disposition: *mut u32,
    ) -> u32;
    safe fn RegCloseKey(key: Handle) -> u32;
    fn RegSetValueExW(key: Handle, name: *const u16, reserved: u32, kind: u32, data: *const u8, n: u32) -> u32;
    fn RegGetValueW(
        key: Handle,
        sub: *const u16,
        name: *const u16,
        flags: u32,
        kind: *mut u32,
        data: *mut c_void,
        n: *mut u32,
    ) -> u32;
    fn RegDeleteKeyValueW(key: Handle, sub: *const u16, name: *const u16) -> u32;
    fn RegDeleteTreeW(key: Handle, sub: *const u16) -> u32;
}

/// A Windows error code.
pub type Error = u32;

fn done(code: u32) -> Result<(), Error> {
    if code == 0 { Ok(()) } else { Err(code) }
}

fn set(key: &str, name: &str, kind: u32, data: &[u8]) -> Result<(), Error> {
    let (key, name) = (wide(key), wide(name));
    let mut open: Handle = 0;
    let null = std::ptr::null();
    // SAFETY: NUL-terminated names; the handle of the key is written to `open`.
    done(unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            0,
            null,
            0,
            KEY_SET_VALUE,
            null.cast(),
            &mut open,
            std::ptr::null_mut(),
        )
    })?;
    // SAFETY: a key opened above, a NUL-terminated name, and as many bytes as `data` has.
    let r = done(unsafe { RegSetValueExW(open, name.as_ptr(), 0, kind, data.as_ptr(), data.len() as u32) });
    RegCloseKey(open);
    r
}

/// Writes a text; the key is made when it is missing.
pub fn set_text(key: &str, name: &str, value: &str) -> Result<(), Error> {
    let bytes: Vec<u8> = wide(value).into_iter().flat_map(u16::to_le_bytes).collect();
    set(key, name, REG_SZ, &bytes)
}

pub fn set_number(key: &str, name: &str, value: u32) -> Result<(), Error> {
    set(key, name, REG_DWORD, &value.to_le_bytes())
}

pub fn text(key: &str, name: &str) -> Option<String> {
    let (key, name) = (wide(key), wide(name));
    let mut buf = [0u16; 1024];
    let mut n = size_of_val(&buf) as u32;
    let kind = std::ptr::null_mut();
    // SAFETY: NUL-terminated names; at most `n` bytes are written to `buf`, with a terminator.
    let r = unsafe {
        let out = buf.as_mut_ptr().cast();
        RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, kind, out, &mut n)
    };
    (r == 0).then(|| narrow(&buf))
}

pub fn number(key: &str, name: &str) -> Option<u32> {
    let (key, name) = (wide(key), wide(name));
    let (mut v, mut n) = (0u32, 4u32);
    let kind = std::ptr::null_mut();
    // SAFETY: NUL-terminated names; four bytes are written to `v`.
    let r = unsafe {
        let out = (&raw mut v).cast();
        RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_DWORD, kind, out, &mut n)
    };
    (r == 0).then_some(v)
}

/// Removes a value. One that is not there is fine.
pub fn delete_value(key: &str, name: &str) -> Result<(), Error> {
    let (key, name) = (wide(key), wide(name));
    // SAFETY: NUL-terminated names.
    match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) } {
        ERROR_FILE_NOT_FOUND => Ok(()),
        code => done(code),
    }
}

/// Whether a whole key may be removed: only Vigil's own entry in the list of apps.
pub fn may_delete(key: &str) -> bool {
    key.strip_suffix(r"\Uninstall\Vigil").is_some_and(|before| before.starts_with(r"Software\"))
}

/// Removes a key with all it holds. Nothing happens to a key that is not Vigil's, whatever a caller passes.
pub fn delete_key(key: &str) -> Result<(), Error> {
    if !may_delete(key) {
        return Err(ERROR_ACCESS_DENIED);
    }
    let key = wide(key);
    // SAFETY: a NUL-terminated name.
    match unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, key.as_ptr()) } {
        ERROR_FILE_NOT_FOUND => Ok(()),
        code => done(code),
    }
}

#[cfg(test)]
mod tests {
    use super::may_delete;

    #[test]
    fn only_vigils_own_key_may_be_deleted() {
        assert!(may_delete(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Vigil"));
        for other in [
            r"Software\Microsoft\Windows\CurrentVersion\Run",
            r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
            r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Vigil Pro",
            r"Software\Vigil",
            r"\Uninstall\Vigil",
            "Software",
            "",
        ] {
            assert!(!may_delete(other), "{other}");
        }
    }
}
