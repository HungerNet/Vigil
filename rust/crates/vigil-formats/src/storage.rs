//! Where Vigil's larger files go: into its own folder, or, for each kind of them, into one that the user chose, such as on another drive.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Replays, check recordings, evidence cards, exported records: the setting, and the folder's name.
pub const REPLAYS: (&str, &str) = ("storage.films", "replays");
pub const CHECKS: (&str, &str) = ("storage.traces", "check recordings");
pub const CARDS: (&str, &str) = ("storage.cards", "cards");
pub const EXPORTS: (&str, &str) = ("storage.exports", "exports");
pub const ALL: [(&str, &str); 4] = [REPLAYS, CHECKS, CARDS, EXPORTS];
/// Developer recordings are always in Vigil's own folder.
pub const DEVELOPER: &str = "developer recordings";

const HOME: &str = if cfg!(windows) { "USERPROFILE" } else { "HOME" };

/// What the user typed or pasted, as a folder. Windows' "Copy as path" puts quotes around it. `None`: nothing, or no whole path.
pub fn typed(text: &str) -> Option<PathBuf> {
    let text = text.trim().trim_matches('"').trim();
    let path = match text.strip_prefix("~/") {
        Some(rest) => PathBuf::from(std::env::var_os(HOME)?).join(rest),
        None => PathBuf::from(text),
    };
    path.is_absolute().then_some(path)
}

/// The folder in the chosen one: everything of Vigil's is together there.
fn within(chosen: &Path, folder: &str) -> PathBuf {
    let ours = chosen.file_name().is_some_and(|n| n.eq_ignore_ascii_case("vigil"));
    if ours { chosen.join(folder) } else { chosen.join("Vigil").join(folder) }
}

/// The folder that has everything of Vigil's within the chosen one, if that is there.
pub fn root(chosen: &str) -> Option<PathBuf> {
    let folder = typed(chosen).filter(|p| p.is_dir())?;
    within(&folder, "-").parent().map(Path::to_owned)
}

/// Where files of this kind go now, and whether that is where the user wants them. The chosen folder has to be there already: a drive that is not
/// plugged in must not become a folder of that name on the full disk. This asks the disk, which can take seconds where one sleeps.
pub fn place(data: &Path, chosen: &str, folder: &str) -> (PathBuf, bool) {
    let own = data.join(folder);
    if chosen.trim().is_empty() {
        return (own, true);
    }
    match typed(chosen).filter(|p| p.is_dir()).map(|p| within(&p, folder)) {
        Some(there) if std::fs::create_dir_all(&there).is_ok() => (there, true),
        _ => (own, false),
    }
}

/// Every folder in which files of this kind can be: the present one first.
pub fn places(data: &Path, chosen: &str, folder: &str) -> Vec<PathBuf> {
    let (now, _) = place(data, chosen, folder);
    let own = data.join(folder);
    if now == own { vec![own] } else { vec![now, own] }
}

/// [`place`] for whoever draws: asked on another thread every few seconds. `None`: not known yet.
pub fn seen(data: &Path, chosen: &str, folder: &str) -> Option<(PathBuf, bool)> {
    type Known = HashMap<(PathBuf, String, String), (Instant, Option<(PathBuf, bool)>)>;
    static KNOWN: Mutex<Option<Known>> = Mutex::new(None);
    if chosen.trim().is_empty() {
        return Some((data.join(folder), true));
    }
    let key = (data.to_path_buf(), chosen.to_string(), folder.to_string());
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    let known = known.get_or_insert_default();
    if let Some((asked, answer)) = known.get(&key)
        && asked.elapsed() < Duration::from_secs(4)
    {
        return answer.clone();
    }
    // (While somebody types, every letter is another folder: only the last ones matter.)
    if known.len() > 64 {
        known.clear();
    }
    let before = known.get(&key).and_then(|k| k.1.clone());
    known.insert(key.clone(), (Instant::now(), before.clone()));
    let _ = std::thread::Builder::new().name("vigil-storage".into()).spawn(move || {
        // (Only looks: nothing is made while a path is typed.)
        let there = typed(&key.1).filter(|p| p.is_dir()).map(|p| (within(&p, &key.2), true));
        let answer = there.unwrap_or_else(|| (key.0.join(&key.2), false));
        if let Some(known) = KNOWN.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
            known.insert(key, (Instant::now(), Some(answer)));
        }
    });
    before
}

/// Moves a file into another folder, also to another drive. Where it is then; the old one stays if that fails.
pub fn move_to(file: &Path, folder: &Path) -> std::io::Result<PathBuf> {
    let name = file.file_name().ok_or(std::io::ErrorKind::InvalidInput)?;
    let to = folder.join(name);
    std::fs::create_dir_all(folder)?;
    if to.exists() {
        return Err(std::io::ErrorKind::AlreadyExists.into());
    }
    if std::fs::rename(file, &to).is_ok() {
        return Ok(to);
    }
    // (To another drive: whole there before it is gone here.)
    let part = folder.join(format!("{}.part", name.to_string_lossy()));
    // (And on the drive itself, which may be pulled out: not only on its way there.)
    let kept = |_| std::fs::OpenOptions::new().write(true).open(&part)?.sync_all();
    let copied = std::fs::copy(file, &part).and_then(kept).and_then(|()| std::fs::rename(&part, &to));
    if let Err(why) = copied {
        let _ = std::fs::remove_file(&part);
        return Err(why);
    }
    std::fs::remove_file(file)?;
    Ok(to)
}

/// Moves what is in this folder into the other one, without the folders in it. Files that somebody may be writing (changed within the last minute)
/// and those whose name is taken there stay. How many went, and how many did not.
pub fn move_all(from: &Path, to: &Path) -> (usize, usize) {
    let (mut moved, mut stayed) = (0, 0);
    for file in std::fs::read_dir(from).into_iter().flatten().flatten() {
        let Ok(about) = file.metadata() else { continue };
        if !about.is_file() {
            continue;
        }
        let old = about.modified().ok().and_then(|t| t.elapsed().ok()).is_some_and(|t| t > Duration::from_secs(60));
        if old && move_to(&file.path(), to).is_ok() { moved += 1 } else { stayed += 1 }
    }
    (moved, stayed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_of_the_users() {
        let root = std::env::temp_dir().join(format!("vigil-storage-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (data, drive) = (root.join("data"), root.join("drive"));
        std::fs::create_dir_all(&drive).unwrap();
        let text = drive.to_str().unwrap();
        assert_eq!(place(&data, "", "films"), (data.join("films"), true));
        assert_eq!(place(&data, "  ", "films"), (data.join("films"), true));
        assert_eq!(place(&data, &format!("\"{text}\" "), "films"), (drive.join("Vigil").join("films"), true));
        assert_eq!(place(&data, "drive", "films"), (data.join("films"), false), "no whole path");

        // The drive is not there: nothing is made in its place.
        let gone = root.join("gone");
        assert_eq!(place(&data, gone.to_str().unwrap(), "films"), (data.join("films"), false));
        assert!(!gone.exists());

        let ours = drive.join("Vigil");
        assert_eq!(places(&data, ours.to_str().unwrap(), "films"), [ours.join("films"), data.join("films")]);

        let file = root.join("match.vfilm");
        std::fs::write(&file, b"film").unwrap();
        let there = move_to(&file, &ours.join("films")).unwrap();
        assert!(!file.exists() && std::fs::read(&there).unwrap() == b"film");
        std::fs::write(&file, b"other").unwrap();
        assert!(move_to(&file, &ours.join("films")).is_err(), "another one of that name stays");
        assert!(file.exists() && std::fs::read(there).unwrap() == b"film");

        let (from, to) = (root.join("from"), root.join("to"));
        std::fs::create_dir_all(from.join("folder")).unwrap();
        std::fs::create_dir_all(&to).unwrap();
        for (name, minutes) in [("old", 5), ("taken", 5), ("written now", 0)] {
            let f = std::fs::File::create(from.join(name)).unwrap();
            f.set_modified(std::time::SystemTime::now() - Duration::from_secs(60 * minutes)).unwrap();
        }
        std::fs::write(to.join("taken"), b"mine").unwrap();
        assert_eq!(move_all(&from, &to), (1, 2));
        assert!(to.join("old").exists() && from.join("taken").exists() && from.join("written now").exists());
        assert_eq!(std::fs::read(to.join("taken")).unwrap(), b"mine");
        std::fs::remove_dir_all(root).unwrap();
    }
}
