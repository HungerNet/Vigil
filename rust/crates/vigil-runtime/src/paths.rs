//! The runtime's data folder (`src/core/paths.cpp`'s `dataDirectory`, P9_PLAN.md G8).

use crate::sys;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The data-folder override every instrument that loads the product DLL sets to a temporary folder
/// (P9_PLAN.md G8): the user's real data is on the development machine.
pub const DATA_DIR_ENV: &str = "VIGIL_DATA_DIR";

static OVERRIDE: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

/// The data folder for this process, before `VIGIL_DATA_DIR` (strict replay runs in its own folder).
pub fn set_override(dir: Option<PathBuf>) {
    *OVERRIDE.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = dir;
}

/// `paths::dataDirectory(fallbackDir)`: `VIGIL_DATA_DIR` when set and not empty; else
/// `%LOCALAPPDATA%\Vigil`; else `<fallback or current folder>\vigil`.
pub fn data_directory(fallback: &Path) -> PathBuf {
    if let Some(dir) = OVERRIDE.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone() {
        return dir;
    }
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

fn copy_skip_existing(from: &Path, to: &Path) {
    if from.is_dir() {
        let _ = std::fs::create_dir_all(to);
        if let Ok(entries) = std::fs::read_dir(from) {
            for e in entries.flatten() {
                copy_skip_existing(&e.path(), &to.join(e.file_name()));
            }
        }
    } else if !to.exists() {
        let _ = std::fs::copy(from, to);
    }
}

/// `paths::migrateLegacyData`: copies `config.json`, `history` and `sessions` from the old data folder
/// when the new one has no settings yet; whether the new one has them afterwards.
pub fn migrate_legacy_data(from: &Path, to: &Path) -> bool {
    if from.as_os_str().is_empty() || to.as_os_str().is_empty() {
        return false;
    }
    if let (Ok(a), Ok(b)) = (std::fs::canonicalize(from), std::fs::canonicalize(to))
        && a == b
    {
        return false;
    }
    if !from.join("config.json").exists() || to.join("config.json").exists() {
        return false;
    }
    let _ = std::fs::create_dir_all(to);
    for item in ["config.json", "history", "sessions"] {
        let src = from.join(item);
        if src.exists() {
            copy_skip_existing(&src, &to.join(item));
        }
    }
    to.join("config.json").exists()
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
