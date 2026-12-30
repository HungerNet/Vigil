//! What Vigil keeps in its data folder, and removing it.

use std::path::{Path, PathBuf};

/// What Vigil keeps in its data folder (docs/ARCHITECTURE.md §4). Removing the data deletes these and the folder, if nothing else is in it.
const DATA: [&str; 21] = [
    "cards",
    "check recordings",
    "config.json",
    "config.json.tmp",
    "developer recordings",
    "diagnostics",
    "exports",
    "films",
    "history",
    "launcher.json",
    "logs",
    "matches",
    "mod",
    "profiles",
    "replays",
    "run",
    "runtime",
    "sessions",
    "shadow",
    "tapes",
    "traces",
];
/// Goes only when it is empty: what is in it, the player put there.
const IMPORTS: &str = "imports";

/// Removes what Vigil keeps, and the folder, if nothing else is in it. `remove`: removes a file or a folder, if it is there.
pub fn remove(data: &Path, mut remove: impl FnMut(PathBuf)) {
    for name in DATA {
        remove(data.join(name));
    }
    for folder in [data.join(IMPORTS), data.to_path_buf()] {
        let _ = std::fs::remove_dir(folder); // Only when it is empty.
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_that_vigil_keeps_can_be_removed() {
        let doc = include_str!("../../../../docs/ARCHITECTURE.md");
        let table = doc.split("## 4. Persistence").nth(1).unwrap().split("\n## ").next().unwrap();
        let mut named: Vec<&str> = table
            .lines()
            .filter_map(|l| l.strip_prefix("| ")?.split_once(" |"))
            .flat_map(|(first, _)| first.split('`').skip(1).step_by(2))
            .map(|path| path.split('/').next().unwrap())
            .collect();
        named.dedup();
        assert!(named.len() > 10, "{named:?}");
        for name in named {
            assert!(name == IMPORTS || DATA.contains(&name), "{name} would stay after Vigil and its data are removed");
        }
    }
}
