//! Installing, replacing and removing Vigil. Everything belongs to the user, in the places that the desktop has for it: the program, its entry
//! among the applications, and, if wanted, the start with the login. What differs between the two systems is in `linux.rs` and `mac/bundle.rs`.

pub use crate::version::{Installed, version_order};
use crate::{kept, logfile, paths};
use std::fs;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

#[cfg(not(target_os = "macos"))]
#[path = "linux.rs"]
mod places;
#[cfg(target_os = "macos")]
#[path = "mac/bundle.rs"]
mod places;

pub use places::Places;
#[cfg(test)]
pub use places::program_for_tests;

/// What is installed: its version and build.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Named {
    pub version: String,
    pub build: String,
}

pub fn installed(places: &Places, exe: &Path, version: &str, build: &str) -> Installed {
    let target = places.exe();
    let Some(there) = places.named().filter(|_| target.is_file()) else { return Installed::Nothing };
    if paths::same_file(exe, &target) {
        // Put into its place by hand: nothing was asked yet.
        if places.data.join("launcher.json").exists() { Installed::This } else { Installed::Nothing }
    } else if (there.version.as_str(), there.build.as_str()) == (version, build) {
        Installed::Same
    } else if version_order(&there.version) < version_order(version) {
        Installed::Older(there.version)
    } else {
        Installed::Other(there.version)
    }
}

/// A file as it must be, whole or not at all: a program that runs from the old one goes on with it.
fn put(path: &Path, bytes: &[u8], mode: u32) -> Result<(), String> {
    if fs::read(path).is_ok_and(|b| b == bytes) {
        return Ok(());
    }
    let folder = path.parent().unwrap_or(path);
    let mut new = path.as_os_str().to_os_string();
    new.push(".new");
    let new = PathBuf::from(new);
    let write = || {
        fs::create_dir_all(folder)?;
        let _ = fs::remove_file(&new);
        let mut file = fs::OpenOptions::new().write(true).create_new(true).mode(mode).open(&new)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&new, path)
    };
    write().map_err(|e: std::io::Error| {
        let _ = fs::remove_file(&new);
        logfile::launcher(&format!("{}: {e}", path.display()));
        format!("Vigil could not write to {}.", folder.display())
    })
}

/// Installs the running `exe`, or replaces an installed one with it.
pub fn install(places: &Places, exe: &Path, version: &str, by_itself: bool) -> Result<(), String> {
    places.put_program(exe, version)?;
    set_starts_itself(places, by_itself)?;
    logfile::launcher(&format!("installed Vigil {version} as {}", places.exe().display()));
    Ok(())
}

/// Only Windows' Vigil replaces itself: a new version is downloaded by hand, and offers to replace this one.
pub fn update(_places: &Places, _bytes: &[u8], _version: &str) -> Result<(), String> {
    Err("On this system a new version is downloaded by hand.".into())
}

pub fn starts_itself(places: &Places) -> bool {
    fs::read_to_string(places.start_file()).is_ok_and(|text| places.starts(&text))
}

pub fn set_starts_itself(places: &Places, on: bool) -> Result<(), String> {
    let file = places.start_file();
    if on {
        return put(&file, places.start_text().as_bytes(), 0o644);
    }
    match fs::remove_file(&file) {
        Err(e) if file.exists() => Err(format!("Vigil could not remove {} ({e}).", file.display())),
        _ => Ok(()),
    }
}

/// Removes Vigil; its data only `with_data`. What could not be removed is returned.
pub fn uninstall(places: &Places, _exe: &Path, with_data: bool) -> Vec<PathBuf> {
    let mut left = Vec::new();
    let mut remove = |p: PathBuf| {
        let gone = if p.is_dir() { fs::remove_dir_all(&p) } else { fs::remove_file(&p) };
        if gone.is_err() && p.exists() {
            left.push(p);
        }
    };
    if starts_itself(places) {
        remove(places.start_file());
    }
    for path in places.all() {
        remove(path);
    }
    if with_data {
        kept::remove(&places.data, &mut remove);
    }
    places.changed();
    left
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_replace_remove() {
        let root = std::env::temp_dir().join(format!("vigil-install-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let p = &Places::in_folder(&root);
        let one = places::program_for_tests(&root.join("one"), b"the first Vigil", "1.0-dev.61");
        let two = places::program_for_tests(&root.join("two"), b"the second Vigil", "1.0-dev.62");
        fs::create_dir_all(p.data.join("history")).unwrap();
        fs::write(p.data.join("config.json"), "{}").unwrap();
        fs::write(p.data.join("something of the user.txt"), "mine").unwrap();
        assert_eq!(installed(p, &one, "1.0-dev.61", crate::BUILD_ID), Installed::Nothing);

        install(p, &one, "1.0-dev.61", true).unwrap();
        assert_eq!(fs::read(p.exe()).unwrap(), b"the first Vigil");
        assert!(starts_itself(p));
        assert_eq!(installed(p, &p.exe(), "1.0-dev.61", crate::BUILD_ID), Installed::Nothing, "never asked");
        fs::write(p.data.join("launcher.json"), "{}").unwrap();
        assert_eq!(installed(p, &p.exe(), "1.0-dev.61", crate::BUILD_ID), Installed::This);
        assert_eq!(installed(p, &one, "1.0-dev.61", crate::BUILD_ID), Installed::Same);
        assert_eq!(installed(p, &two, "1.0-dev.62", crate::BUILD_ID), Installed::Older("1.0-dev.61".into()));
        assert_eq!(installed(p, &two, "1.0-dev.60", crate::BUILD_ID), Installed::Other("1.0-dev.61".into()));

        install(p, &two, "1.0-dev.62", false).unwrap();
        assert_eq!(fs::read(p.exe()).unwrap(), b"the second Vigil");
        assert!(!starts_itself(p));
        // The installed one again, as when it was put there by hand.
        install(p, &p.exe(), "1.0-dev.62", true).unwrap();
        assert!(fs::read(p.exe()).unwrap() == b"the second Vigil" && starts_itself(p));

        assert_eq!(uninstall(p, &p.exe(), false), Vec::<PathBuf>::new());
        assert!(!p.exe().exists() && !starts_itself(p) && !p.start_file().exists());
        assert!(p.data.join("config.json").exists());
        install(p, &one, "1.0-dev.61", true).unwrap();
        assert_eq!(uninstall(p, &one, true), Vec::<PathBuf>::new());
        let rest: Vec<_> = fs::read_dir(&p.data).unwrap().flatten().map(|f| f.file_name()).collect();
        assert_eq!(rest, ["something of the user.txt"]);
        assert!(one.exists(), "what was downloaded stays");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn another_programs_start_stays() {
        let root = std::env::temp_dir().join(format!("vigil-install-other-{}", std::process::id()));
        let p = &Places::in_folder(&root);
        fs::create_dir_all(p.start_file().parent().unwrap()).unwrap();
        fs::write(p.start_file(), "Exec=/another/vigil").unwrap();
        assert!(!starts_itself(p));
        uninstall(p, &p.exe(), false);
        assert!(p.start_file().exists());
        fs::remove_dir_all(root).unwrap();
    }
}
