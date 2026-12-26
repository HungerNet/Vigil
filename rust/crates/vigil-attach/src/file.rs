//! Vigil's file, which the game's Java starts: inside this program, or beside it.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::{fs, io};

/// The file that this program carries; empty when it was built without (build.rs).
const INSIDE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/Vigil.jar"));

const MISSING: &str = "Vigil-Mod-<version>.jar has to be in the same folder as this program";

/// Where the file is now. Java needs one on the disk, and the launcher's line (`-javaagent:`) one that stays where it is.
pub fn bring() -> Result<PathBuf, String> {
    // (Also the one beside the program is copied: macOS asks the player whether the game may look into the downloads, and the launcher's line needs a
    // file that nobody tidies away.)
    let beside = if INSIDE.is_empty() { beside().and_then(|f| fs::read(f).ok()) } else { None };
    let file = match &beside {
        Some(file) => file,
        None if INSIDE.is_empty() => return Err(MISSING.into()),
        None => INSIDE,
    };
    let folder = file_folder(|name| std::env::var_os(name)).ok_or("this user has no home folder")?;
    put(file, &folder).map_err(|e| format!("{}: {e}", folder.display()))
}

/// Where the file stays: in Vigil's folder. On macOS that has a space in its name ("Application Support"), at which a launcher would cut the line
/// `-javaagent:` in two; so the file is beside it there.
fn file_folder(variable: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let given = |name| variable(name).is_some_and(|v| !v.is_empty());
    if cfg!(target_os = "macos") && !given("VIGIL_DATA_DIR") {
        return variable("HOME").filter(|v| !v.is_empty()).map(|home| Path::new(&home).join("Library/Vigil"));
    }
    data_folder(variable)
}

/// Vigil's folder, as `Library.java` has it.
pub fn data_folder(variable: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let given = |name| variable(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(folder) = given("VIGIL_DATA_DIR") {
        return Some(folder);
    }
    if cfg!(target_os = "macos") {
        return Some(given("HOME")?.join("Library/Application Support/Vigil"));
    }
    match given("XDG_DATA_HOME").filter(|f| f.is_absolute()) {
        Some(data) => Some(data.join("Vigil")),
        None => Some(given("HOME")?.join(".local/share/Vigil")),
    }
}

/// Puts the file there if it is not. A new version takes the old one's place in one step: a game that has the old one open keeps it.
fn put(file: &[u8], folder: &Path) -> io::Result<PathBuf> {
    let to = folder.join("Vigil-Inject.jar");
    if fs::read(&to).is_ok_and(|there| there == file) {
        return Ok(to);
    }
    fs::create_dir_all(folder)?;
    let new = folder.join(format!("Vigil-Inject.jar.{}", std::process::id()));
    let done = fs::write(&new, file).and_then(|()| fs::rename(&new, &to));
    if done.is_err() {
        let _ = fs::remove_file(&new);
    }
    done.map(|()| to)
}

/// Vigil's file in this program's folder, or in a Mac application's folder for such; of several, the one that was put there last.
fn beside() -> Option<PathBuf> {
    let folder = std::env::current_exe().ok()?.parent()?.to_path_buf();
    let all =
        [folder.join("../Resources"), folder].into_iter().filter_map(|f| fs::read_dir(f).ok()).flatten().flatten();
    all.filter(|f| f.file_name().to_str().is_some_and(|n| n.starts_with("Vigil-") && n.ends_with(".jar")))
        .max_by_key(|f| f.metadata().and_then(|m| m.modified()).ok())
        .map(|f| f.path())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_is_the_mods() {
        let with =
            |all: &'static [(&str, &str)]| data_folder(|name| all.iter().find(|v| v.0 == name).map(|v| v.1.into()));
        assert_eq!(with(&[("VIGIL_DATA_DIR", "/v"), ("HOME", "/h")]), Some("/v".into()));
        assert_eq!(with(&[]), None);
        if cfg!(target_os = "linux") {
            assert_eq!(with(&[("HOME", "/h"), ("XDG_DATA_HOME", "/d")]), Some("/d/Vigil".into()));
            assert_eq!(with(&[("HOME", "/h"), ("XDG_DATA_HOME", "not/whole")]), Some("/h/.local/share/Vigil".into()));
        }
        if cfg!(target_os = "macos") {
            assert_eq!(with(&[("HOME", "/h")]), Some("/h/Library/Application Support/Vigil".into()));
        }
    }

    #[test]
    fn a_launcher_does_not_cut_the_line_in_two() {
        let home = |name: &str| (name == "HOME").then(|| "/Users/me".into());
        assert!(!file_folder(home).unwrap().to_str().unwrap().contains(' '));
        assert_eq!(file_folder(|name| (name == "VIGIL_DATA_DIR").then(|| "/v".into())), Some("/v".into()));
        assert_eq!(file_folder(|_| None), None);
    }

    #[test]
    fn an_older_file_is_replaced_and_nothing_else_stays() {
        let folder = std::env::temp_dir().join(format!("vigil-attach-{}", std::process::id()));
        for file in [&b"old"[..], b"new", b"new"] {
            assert_eq!(fs::read(put(file, &folder).unwrap()).unwrap(), file);
            assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        }
        fs::remove_dir_all(&folder).unwrap();
    }
}
