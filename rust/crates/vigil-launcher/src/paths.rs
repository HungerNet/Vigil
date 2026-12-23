//! Folders (the C++ `src/core/paths.cpp`'s launcher half): `%LOCALAPPDATA%\Vigil`, its runtime folder, the
//! one-time carry-over from a 2.0 folder layout, and `std::filesystem::path::lexically_normal` as MSVC
//! computes it (the pinned-shortcut comparison uses it).
//!
//! Paths are kept as UTF-16 (`PathBuf`) end to end: the C++ launcher narrowed them to the ANSI code page
//! (`path::string()`), which fails for a profile folder outside it (P8_PLAN.md §1.4 A4).

use std::path::{Path, PathBuf};

/// `paths::dataDirectory()`: `%LOCALAPPDATA%\Vigil`, else `<current folder>\vigil`.
pub fn data_directory() -> PathBuf {
    match crate::sys::local_app_data() {
        Some(base) if !base.as_os_str().is_empty() => base.join("Vigil"),
        _ => std::env::current_dir().unwrap_or_default().join("vigil"),
    }
}

/// `paths::runtimeDirectory()` (C++, removed at the P8 completion: only the launcher wrote this folder).
pub fn runtime_directory() -> PathBuf {
    data_directory().join("runtime")
}

/// Whether both paths lead to one existing file.
pub fn same_file(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

/// `fs::copy(from, to, recursive | skip_existing)`, errors ignored as the C++ caller ignores them.
fn copy_recursive_skip_existing(from: &Path, to: &Path) {
    let Ok(meta) = std::fs::metadata(from) else { return };
    if meta.is_file() {
        if !to.exists() {
            let _ = std::fs::copy(from, to);
        }
    } else if meta.is_dir() {
        let _ = std::fs::create_dir(to);
        let Ok(entries) = std::fs::read_dir(from) else { return };
        for e in entries.flatten() {
            copy_recursive_skip_existing(&e.path(), &to.join(e.file_name()));
        }
    }
}

/// `paths::migrateLegacyData`: copies config.json, history and sessions from a 2.0 layout once, never
/// over existing data.
pub fn migrate_legacy_data(legacy: &Path, data: &Path) -> bool {
    if legacy.as_os_str().is_empty() || data.as_os_str().is_empty() {
        return false;
    }
    if same_file(legacy, data) || !legacy.join("config.json").exists() || data.join("config.json").exists() {
        return false;
    }
    let _ = std::fs::create_dir_all(data);
    for item in ["config.json", "history", "sessions"] {
        let src = legacy.join(item);
        if src.exists() {
            copy_recursive_skip_existing(&src, &data.join(item));
        }
    }
    data.join("config.json").exists()
}

fn is_sep(c: char) -> bool {
    c == '\\' || c == '/'
}

/// `std::filesystem::path(p).lexically_normal()` on Windows (MSVC): the root name kept as written, one
/// backslash for every run of separators, `.` removed, `name\..` resolved, `..` after the root dropped,
/// no separator after a final `..`, `.` for a result that became empty (an empty path stays empty).
pub fn lexically_normal(p: &str) -> String {
    let chars: Vec<char> = p.chars().collect();
    let mut i = 0;
    let mut root_name = String::new();
    if chars.len() >= 2 && chars[1] == ':' && chars[0].is_ascii_alphabetic() {
        root_name = chars[..2].iter().collect();
        i = 2;
    } else if chars.len() >= 3 && is_sep(chars[0]) && is_sep(chars[1]) && !is_sep(chars[2]) {
        // \\server (also \\?\ and \\.\ prefixes): the root name runs to the next separator.
        let mut j = 2;
        while j < chars.len() && !is_sep(chars[j]) {
            j += 1;
        }
        root_name = chars[..j].iter().map(|&c| if c == '/' { '\\' } else { c }).collect();
        i = j;
    }
    let has_root_dir = i < chars.len() && is_sep(chars[i]);
    let rest: String = chars[i..].iter().collect();
    let names: Vec<&str> = rest.split(is_sep).filter(|s| !s.is_empty()).collect();
    let mut trailing = rest.chars().last().is_some_and(is_sep) && !names.is_empty();
    let mut stack: Vec<&str> = Vec::new();
    for (k, &n) in names.iter().enumerate() {
        let last = k + 1 == names.len();
        match n {
            "." => {
                if last {
                    trailing = true;
                }
            }
            ".." => {
                if stack.last().is_some_and(|&t| t != "..") {
                    stack.pop();
                    if last {
                        trailing = true;
                    }
                } else if !has_root_dir {
                    stack.push("..");
                }
            }
            _ => stack.push(n),
        }
    }
    if stack.last() == Some(&"..") || stack.is_empty() {
        trailing = false;
    }
    let mut out = root_name;
    if has_root_dir {
        out.push('\\');
    }
    out.push_str(&stack.join("\\"));
    if trailing {
        out.push('\\');
    }
    if out.is_empty() && !p.is_empty() {
        out.push('.');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::lexically_normal as n;

    #[test]
    fn lexically_normal_matches_msvc() {
        // Every pair is what MSVC 19.52's std::filesystem::path::lexically_normal gives (recorded with a
        // probe compiled by the toolchain that builds the C++ launcher, P8).
        for (input, msvc) in [
            ("foo/./bar/..", "foo\\"),
            ("foo/.///bar/../", "foo\\"),
            ("C:/Users/x/Vigil.exe", "C:\\Users\\x\\Vigil.exe"),
            ("C:\\a\\..\\b\\.\\Vigil.exe", "C:\\b\\Vigil.exe"),
            ("C:\\..", "C:\\"),
            ("a/..", "."),
            ("../a", "..\\a"),
            ("a/../../b", "..\\b"),
            ("../", ".."),
            ("", ""),
            ("C:rel\\x", "C:rel\\x"),
            ("\\\\server\\share\\x\\..\\y", "\\\\server\\share\\y"),
            ("C:\\dir\\", "C:\\dir\\"),
            ("C:\\dir\\.", "C:\\dir\\"),
            ("C:\\dir\\..\\..\\..\\x", "C:\\x"),
            ("\\rooted\\..\\..\\x", "\\x"),
            ("//server//share//x", "\\\\server\\share\\x"),
            ("C:\\\\\\\\a\\\\\\\\b", "C:\\a\\b"),
            (".", "."),
            ("..", ".."),
            ("./a/./", "a\\"),
            ("a/b/../../..", ".."),
            ("C:a\\..\\..\\b", "C:..\\b"),
            ("\\\\?\\C:\\x\\..\\y", "\\\\?\\C:\\y"),
            ("C:/EXE/./Vigil.exe", "C:\\EXE\\Vigil.exe"),
            ("x\\..\\", "."),
            ("x/y/../../z/", "z\\"),
        ] {
            assert_eq!(n(input), msvc, "{input:?}");
        }
    }
}
