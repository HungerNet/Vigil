//! Release validation (no window, no game, nothing written outside %TEMP%), as the C++ launcher does it:
//!
//!   Vigil.exe --self-check <report.json>   verifies that this executable and the runtime embedded in it
//!                                           are the same version and build; exit code 0/1
//!   Vigil.exe --version <out.txt>          writes "<version> <build>"
//!
//! The workflow runs both before publishing (docs/RELEASE_PROCESS.md); the report is byte-identical to
//! the C++ launcher's (vigil-formats' JSON writer is core/json's).

use crate::guard::{self, RuntimeInfo};
use crate::{sha256, sys};
use std::path::Path;
use vigil_formats::json::{self, Value};

/// Whether `b` is a 64-bit DLL: MZ header, PE signature, AMD64 machine, DLL characteristic.
pub fn is_x64_dll(b: &[u8]) -> bool {
    const IMAGE_FILE_MACHINE_AMD64: u16 = 0x8664;
    const IMAGE_FILE_DLL: u16 = 0x2000;
    if !(b.len() > 0x200 && b[0] == b'M' && b[1] == b'Z') {
        return false;
    }
    let off = u32::from_le_bytes([b[0x3C], b[0x3D], b[0x3E], b[0x3F]]) as usize;
    let u16_at = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
    off.checked_add(24).is_some_and(|end| end < b.len())
        && &b[off..off + 4] == b"PE\0\0"
        && u16_at(off + 4) == IMAGE_FILE_MACHINE_AMD64
        && (u16_at(off + 22) & IMAGE_FILE_DLL) != 0
}

/// The report for this executable and `embedded`, and whether every check passed.
pub fn report(version: &str, build: &str, exe: &Path, embedded: Option<&[u8]>) -> (Value, bool) {
    let mut report = Value::object();
    let mut checks = Value::array();
    let mut ok = true;
    let mut check = |name: &str, pass: bool, detail: &str| {
        let mut c = Value::object();
        c.set("check", Value::str(name));
        c.set("pass", Value::Bool(pass));
        c.set("detail", Value::str(detail));
        checks.push(c);
        ok = ok && pass;
    };
    report.set("exeVersion", Value::str(version));
    report.set("exeBuild", Value::str(build));

    let mut own = RuntimeInfo::default();
    let own_read = guard::read_module_version(exe, &mut own);
    check(
        "exe version resource",
        own_read && own.version == version && own.build == build,
        &if own_read { format!("{} / {}", own.version, own.build) } else { "unreadable".to_string() },
    );

    let embedded = embedded.filter(|b| !b.is_empty());
    check(
        "runtime embedded",
        embedded.is_some(),
        &embedded.map(|b| format!("{} bytes", b.len())).unwrap_or_else(|| "resource 301 missing".to_string()),
    );
    if let Some(bytes) = embedded {
        let sha = sha256::hex(bytes);
        report.set("runtimeSha256", Value::str(&sha));
        report.set("runtimeSize", Value::num(bytes.len() as f64));
        let pe = is_x64_dll(bytes);
        check("runtime is a 64-bit DLL", pe, if pe { "x64 DLL" } else { "not an x64 DLL" });
        // Read the embedded runtime's version resource from a temporary copy.
        let tmp = std::env::temp_dir().join(format!("Vigil-selfcheck-{}.dll", sys::GetCurrentProcessId()));
        let _ = std::fs::write(&tmp, bytes);
        let mut rt = RuntimeInfo::default();
        let rt_read = guard::read_module_version(&tmp, &mut rt);
        let _ = std::fs::remove_file(&tmp);
        report.set("runtimeVersion", Value::str(&rt.version));
        report.set("runtimeBuild", Value::str(&rt.build));
        check(
            "runtime version matches exe",
            rt_read && rt.version == version,
            if rt_read { &rt.version } else { "unreadable" },
        );
        check(
            "runtime build matches exe",
            rt_read && rt.build == build,
            if rt_read { &rt.build } else { "unreadable" },
        );
        check("runtime hash computed", sha.len() == 64, &sha);
    }
    report.set("checks", checks);
    report.set("ok", Value::Bool(ok));
    (report, ok)
}

/// `Vigil.exe --self-check <report>`: exit code 0 when every check passed.
pub fn run(report_path: &Path) -> i32 {
    let (report, ok) = report(crate::VERSION, crate::BUILD_ID, &sys::exe_path().1, crate::flow::embedded_runtime());
    let _ = std::fs::write(report_path, json::write(&report, 2));
    if ok { 0 } else { 1 }
}

/// `Vigil.exe --version <out>`.
pub fn write_version(out: &Path) -> i32 {
    let _ = std::fs::write(out, format!("{} {}\n", crate::VERSION, crate::BUILD_ID));
    0
}

#[cfg(test)]
mod tests {
    use super::is_x64_dll;

    fn pe(machine: u16, characteristics: u16) -> Vec<u8> {
        let mut b = vec![0u8; 0x400];
        b[0] = b'M';
        b[1] = b'Z';
        b[0x3C..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        b[0x80..0x84].copy_from_slice(b"PE\0\0");
        b[0x84..0x86].copy_from_slice(&machine.to_le_bytes());
        b[0x96..0x98].copy_from_slice(&characteristics.to_le_bytes());
        b
    }

    #[test]
    fn x64_dll_test_is_the_cpp_one() {
        assert!(is_x64_dll(&pe(0x8664, 0x2022)));
        assert!(!is_x64_dll(&pe(0x014c, 0x2022)), "x86");
        assert!(!is_x64_dll(&pe(0x8664, 0x0022)), "an executable");
        let mut b = pe(0x8664, 0x2022);
        b[0x3C..0x40].copy_from_slice(&0xFFFF_FFF0u32.to_le_bytes());
        assert!(!is_x64_dll(&b), "header offset out of range");
        assert!(!is_x64_dll(&pe(0x8664, 0x2022)[..0x200]), "too small");
        let mut b = pe(0x8664, 0x2022);
        b[0] = b'Z';
        assert!(!is_x64_dll(&b));
    }
}
