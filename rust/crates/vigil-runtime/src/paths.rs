//! The runtime's data folder (`src/core/paths.cpp`'s `dataDirectory`, P9_PLAN.md G8).

use crate::sys;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The data-folder override every instrument that loads the product DLL sets to a temporary folder
/// (P9_PLAN.md G8): the user's real data is on the development machine.
pub const DATA_DIR_ENV: &str = "VIGIL_DATA_DIR";

/// `paths::dataDirectory(fallbackDir)`: `VIGIL_DATA_DIR` when set and not empty; else
/// `%LOCALAPPDATA%\Vigil`; else `<fallback or current folder>\vigil`.
pub fn data_directory(fallback: &Path) -> PathBuf {
    data_directory_with(std::env::var_os(DATA_DIR_ENV), sys::local_app_data(), fallback)
}

fn data_directory_with(env: Option<OsString>, local: Option<PathBuf>, fallback: &Path) -> PathBuf {
    if let Some(dir) = env.filter(|d| !d.is_empty()) {
        return PathBuf::from(dir);
    }
    match local {
        Some(base) if !base.as_os_str().is_empty() => base.join("Vigil"),
        _ if fallback.as_os_str().is_empty() => std::env::current_dir().unwrap_or_default().join("vigil"),
        _ => fallback.join("vigil"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn override_known_folder_and_fallbacks() {
        let local = Some(PathBuf::from(r"C:\Users\u\AppData\Local"));
        let fb = Path::new(r"D:\dll");
        assert_eq!(data_directory_with(Some(r"E:\tmp\v".into()), local.clone(), fb), PathBuf::from(r"E:\tmp\v"));
        assert_eq!(
            data_directory_with(Some(OsString::new()), local.clone(), fb),
            PathBuf::from(r"C:\Users\u\AppData\Local\Vigil")
        );
        assert_eq!(data_directory_with(None, local, fb), PathBuf::from(r"C:\Users\u\AppData\Local\Vigil"));
        assert_eq!(data_directory_with(None, None, fb), PathBuf::from(r"D:\dll\vigil"));
        let cwd = std::env::current_dir().unwrap();
        assert_eq!(data_directory_with(None, Some(PathBuf::new()), Path::new("")), cwd.join("vigil"));
    }
}
