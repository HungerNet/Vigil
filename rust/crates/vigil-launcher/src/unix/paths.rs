//! Folders: Vigil's data folder, as the library in the game and `Library.java` have it.

use std::path::{Path, PathBuf};

/// Without a home folder: the folder for temporary files, so that a log is written at least there.
pub fn data_directory() -> PathBuf {
    vigil_attach::file::data_folder(|name| std::env::var_os(name)).unwrap_or_else(|| std::env::temp_dir().join("Vigil"))
}

/// The user's home folder.
pub fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from).filter(|h| h.is_absolute())
}

/// Whether both paths lead to one existing file.
pub fn same_file(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}
