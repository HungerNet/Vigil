//! Replays and recordings had other names until 1.0-alpha.13. At its start Vigil gives the files that are there the names and the folders of today, so
//! that nothing else has to know the old ones.

use crate::match_recorder::{dated, digits};
use std::path::{Path, PathBuf};
use vigil_formats::storage;

/// The folders of then and now, and the ending of the files in them.
const FOLDERS: [(&str, &str, &str, &str); 3] = [
    ("films", storage::REPLAYS.1, "vfilm", "vreplay"),
    ("traces", storage::CHECKS.1, "vtrace", "vcheck"),
    ("tapes", storage::DEVELOPER, "vtape", "vdev"),
];

/// The name of today for `name`; `None` for what is not one of these files, or has such a name already.
fn of_today(name: &str) -> Option<String> {
    let (stem, ending) = name.rsplit_once('.')?;
    let (_, _, _, now) = FOLDERS.iter().find(|f| f.2 == ending)?;
    // When it was made, in either form.
    let when = |before: &str, after: &str| {
        let short = stem.strip_prefix(before).filter(|s| digits(s, "00000000-000000")).map(dated);
        short.or_else(|| stem.strip_prefix(after).filter(|s| digits(s, "0000-00-00 00.00.00")).map(str::to_owned))
    };
    let stem = match ending {
        "vfilm" => when("match-", "Vigil match ").map(|w| format!("Vigil replay {w}")),
        "vtrace" => when("match-", "Vigil match ")
            .map(|w| format!("Vigil check recording {w} match"))
            .or_else(|| when("trace-", "Vigil recording ").map(|w| format!("Vigil check recording {w}"))),
        _ => stem
            .strip_suffix("-rust")
            .filter(|s| digits(s, "00000000-000000"))
            .map(|s| format!("Vigil developer recording {}", dated(s))),
    }
    // (One that somebody named themselves keeps that name.)
    .unwrap_or_else(|| stem.to_owned());
    Some(format!("{stem}.{now}"))
}

/// Gives a file its new place, unless something is there already. (Within one drive: it is there whole or not at all.)
fn put(from: &Path, to: &Path) -> bool {
    !to.exists() && std::fs::rename(from, to).is_ok()
}

/// Does that in `root`, which is Vigil's folder or the one within a folder of the user's. How many files have a new name.
fn port_in(root: &Path) -> usize {
    let mut n = 0;
    for (before, now, _, _) in FOLDERS {
        let (before, now) = (root.join(before), root.join(now));
        // Also those that somebody puts into the new folder later on.
        for folder in [&before, &now] {
            let files: Vec<PathBuf> =
                std::fs::read_dir(folder).into_iter().flatten().flatten().map(|f| f.path()).collect();
            for file in files.iter().filter(|f| f.is_file()) {
                let Some(name) = file.file_name().and_then(|n| n.to_str()).and_then(of_today) else { continue };
                if std::fs::create_dir_all(&now).is_ok() {
                    // One that a game writes at this moment stays where Windows holds it, until the next start.
                    n += usize::from(put(file, &now.join(name)));
                }
            }
        }
        let copies = before.join(crate::copy_to_send::FOLDER);
        if copies.is_dir() && std::fs::create_dir_all(&now).is_ok() {
            put(&copies, &now.join(crate::copy_to_send::FOLDER));
        }
        // (Goes only when it is empty: what else is in it is the user's.)
        let _ = std::fs::remove_dir(&before);
    }
    n
}

/// The same for Vigil's own folder and for those that the user chose for replays and recordings.
pub fn port(data: &Path, chosen: &[String]) -> usize {
    let mut roots = vec![data.to_owned()];
    for folder in chosen {
        if let Some(root) = storage::root(folder)
            && !roots.contains(&root)
        {
            roots.push(root);
        }
    }
    roots.iter().map(|root| port_in(root)).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_old_name_has_one_of_today() {
        for (before, now) in [
            ("match-20261228-120000.vfilm", "Vigil replay 2026-12-28 12.00.00.vreplay"),
            ("Vigil match 2026-12-28 12.00.00.vfilm", "Vigil replay 2026-12-28 12.00.00.vreplay"),
            ("match-20261228-120000.vtrace", "Vigil check recording 2026-12-28 12.00.00 match.vcheck"),
            ("Vigil match 2026-12-28 12.00.00.vtrace", "Vigil check recording 2026-12-28 12.00.00 match.vcheck"),
            ("trace-20261228-120000.vtrace", "Vigil check recording 2026-12-28 12.00.00.vcheck"),
            ("Vigil recording 2026-12-28 12.00.00.vtrace", "Vigil check recording 2026-12-28 12.00.00.vcheck"),
            ("20261228-120000-rust.vtape", "Vigil developer recording 2026-12-28 12.00.00.vdev"),
            ("the cheater.vtrace", "the cheater.vcheck"),
            // Not one that Vigil may delete to make room.
            ("match-mine.vtrace", "match-mine.vcheck"),
        ] {
            assert_eq!(of_today(before).as_deref(), Some(now));
            assert_eq!(of_today(now), None);
        }
        assert_eq!(of_today("notes.txt"), None);
    }

    #[test]
    fn old_files_move_once_and_none_is_lost() {
        let data = std::env::temp_dir().join(format!("vigil-old-names-{}", std::process::id()));
        let drive = data.join("drive");
        let write = |at: PathBuf, text: &str| {
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, text).unwrap();
        };
        write(data.join("films/match-20261228-120000.vfilm"), "film");
        write(data.join("traces/trace-20261228-120000.vtrace"), "one");
        write(data.join("traces/to send/a.zip"), "copy");
        write(data.join("traces/notes.txt"), "the user's");
        write(drive.join("Vigil/films/Vigil match 2026-12-28 12.00.00.vfilm"), "far");
        // Something has the new name already: neither of the two may go.
        write(data.join("tapes/20261228-120000-rust.vtape"), "old");
        write(data.join("developer recordings/Vigil developer recording 2026-12-28 12.00.00.vdev"), "new");
        let chosen = [drive.to_string_lossy().into_owned(), String::new(), "/not/there".into()];
        assert_eq!(port(&data, &chosen), 3);
        assert_eq!(port(&data, &chosen), 0);
        let read = |at: &str| std::fs::read_to_string(data.join(at)).unwrap();
        assert_eq!(read("replays/Vigil replay 2026-12-28 12.00.00.vreplay"), "film");
        assert_eq!(read("check recordings/Vigil check recording 2026-12-28 12.00.00.vcheck"), "one");
        assert_eq!(read("check recordings/to send/a.zip"), "copy");
        assert_eq!(read("traces/notes.txt"), "the user's");
        assert_eq!(read("drive/Vigil/replays/Vigil replay 2026-12-28 12.00.00.vreplay"), "far");
        assert_eq!(read("tapes/20261228-120000-rust.vtape"), "old");
        assert_eq!(read("developer recordings/Vigil developer recording 2026-12-28 12.00.00.vdev"), "new");
        assert!(!data.join("films").exists());
        std::fs::remove_dir_all(&data).unwrap();
    }
}
