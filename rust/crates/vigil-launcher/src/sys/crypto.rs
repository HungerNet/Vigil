//! Windows' own check of a signature (CNG): ECDSA on the curve P-256.

use super::{Handle, wide};
use std::ffi::c_void;

// SAFETY: the documented bcrypt.dll exports with their C signatures; NTSTATUS is negative on failure.
#[link(name = "bcrypt")]
unsafe extern "system" {
    fn BCryptOpenAlgorithmProvider(out: *mut Handle, name: *const u16, provider: *const u16, flags: u32) -> i32;
    fn BCryptImportKeyPair(
        algorithm: Handle,
        with: Handle,
        kind: *const u16,
        out: *mut Handle,
        blob: *const u8,
        n: u32,
        flags: u32,
    ) -> i32;
    fn BCryptVerifySignature(
        key: Handle,
        padding: *const c_void,
        hash: *const u8,
        n: u32,
        signature: *const u8,
        m: u32,
        flags: u32,
    ) -> i32;
    safe fn BCryptDestroyKey(key: Handle) -> i32;
    safe fn BCryptCloseAlgorithmProvider(algorithm: Handle, flags: u32) -> i32;
}

/// Whether `signature` (r and s) is that of the SHA-256 `hash` by the owner of `key` (x and y). False for everything that goes wrong.
pub fn is_signed(key: &[u8; 64], hash: &[u8; 32], signature: &[u8; 64]) -> bool {
    let (algorithm_name, kind) = (wide("ECDSA_P256"), wide("ECCPUBLICBLOB"));
    // BCRYPT_ECCKEY_BLOB: "ECS1", the bytes of a coordinate, the point.
    let mut blob = [0u8; 72];
    blob[..4].copy_from_slice(b"ECS1");
    blob[4] = 32;
    blob[8..].copy_from_slice(key);
    let (mut algorithm, mut imported): (Handle, Handle) = (0, 0);
    // SAFETY: NUL-terminated names, the default provider, and a handle to fill.
    if unsafe { BCryptOpenAlgorithmProvider(&mut algorithm, algorithm_name.as_ptr(), std::ptr::null(), 0) } < 0 {
        return false;
    }
    // SAFETY: the open algorithm; the blob with its length.
    let status =
        unsafe { BCryptImportKeyPair(algorithm, 0, kind.as_ptr(), &mut imported, blob.as_ptr(), blob.len() as u32, 0) };
    let mut good = false;
    if status >= 0 {
        // SAFETY: the imported key; both buffers with their lengths; ECDSA has no padding.
        good =
            unsafe { BCryptVerifySignature(imported, std::ptr::null(), hash.as_ptr(), 32, signature.as_ptr(), 64, 0) }
                == 0;
        BCryptDestroyKey(imported);
    }
    BCryptCloseAlgorithmProvider(algorithm, 0);
    good
}
