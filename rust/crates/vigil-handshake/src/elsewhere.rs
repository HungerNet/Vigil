//! The handshake where there is no Windows (docs/plans/INJECT_LINUX_MACOS.md): one file for each game, in the folder where Java and its tools
//! meet as well. The runtime makes it, says in it what it is and how far it got, and holds a lock on it: the system gives that back when the
//! game ends, however it ends. So a file that nobody holds says nothing.
//!
//! **The file's name and its first line of bytes never change**, as with Windows' objects: a launcher meets runtimes of other versions.

use crate::unix::user;
use crate::{INFO_SIZE, RuntimeInfo, block, info_block, parse_info, text, until_nul};
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io;
use std::os::unix::fs::{FileExt, MetadataExt, OpenOptionsExt};
use std::path::Path;

/// A [`crate::info_block`], how far the runtime got ("r": it draws), and why it could not go on.
const SIZE: usize = 1024;
/// Not through a link that somebody else has put there.
const NO_LINKS: i32 = if cfg!(target_os = "macos") { 0x100 } else { 0o400000 };

/// The name of a game's file. `pid`: the game's number where it runs, which in a container is not the one outside.
pub fn name(pid: u32) -> String {
    format!(".vigil_pid{pid}")
}

/// What a runtime has said.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Told {
    pub runtime: RuntimeInfo,
    /// It draws in the game.
    pub ready: bool,
    /// Why it could not start.
    pub why: String,
}

/// Whether nobody holds the file. A shared lock: two who only ask do not take each other for a runtime.
fn is_left(file: &File) -> bool {
    !matches!(file.try_lock_shared(), Err(TryLockError::WouldBlock))
}

/// What the runtime says that holds this file. None: there is none. A file that a game has left behind is removed.
pub fn told(path: &Path) -> Option<Told> {
    let file = OpenOptions::new().read(true).custom_flags(NO_LINKS).open(path).ok()?;
    let about = file.metadata().ok()?;
    if about.uid() != user() || !about.is_file() {
        return None;
    }
    if is_left(&file) {
        let _ = fs::remove_file(path);
        return None;
    }
    let mut bytes = [0; SIZE];
    let mut n = 0;
    while let Ok(more @ 1..) = file.read_at(&mut bytes[n..], n as u64) {
        n += more;
    }
    let mut told = Told::default();
    if !parse_info(&bytes[..INFO_SIZE], &mut told.runtime) {
        return None;
    }
    told.ready = bytes[INFO_SIZE] == b'r';
    told.why = text(until_nul(&bytes[INFO_SIZE + 1..]));
    Some(told)
}

/// This process's claim to be the game with a Vigil runtime, for as long as it lives.
#[derive(Debug)]
pub struct Claim {
    file: File,
    version: String,
    build: String,
    by_mod: bool,
}

impl Claim {
    /// Says in `folder` that this runtime has started. The file appears whole and held: whoever finds it can believe it.
    pub fn take(folder: &Path, version: &str, build: &str, by_mod: bool) -> io::Result<Claim> {
        let path = folder.join(name(std::process::id()));
        let new = folder.join(format!("{}.new", name(std::process::id())));
        let _ = fs::remove_file(&new);
        let file = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&new)?;
        let claim = Claim { file, version: version.into(), build: build.into(), by_mod };
        let done = claim.file.lock().and_then(|()| claim.say(false, false, "")).and_then(|()| fs::rename(&new, &path));
        if done.is_err() {
            let _ = fs::remove_file(&new);
        }
        done.map(|()| claim)
    }

    fn say(&self, ready: bool, failed: bool, why: &str) -> io::Result<()> {
        let info = info_block(&self.version, &self.build, failed, self.by_mod);
        let rest: [u8; SIZE - INFO_SIZE] = block(&[if ready { b"r" } else { b"-" }, why.as_bytes()]);
        let mut all = [0; SIZE];
        all[..INFO_SIZE].copy_from_slice(&info);
        all[INFO_SIZE..].copy_from_slice(&rest);
        self.file.write_all_at(&all, 0)
    }

    /// It draws in the game.
    pub fn ready(&self) {
        let _ = self.say(true, false, "");
    }

    /// It could not start: a later launch must say so instead of "Vigil is already running".
    pub fn failed(&self, why: &str) {
        let _ = self.say(false, true, why);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_two_halves_understand_each_other() {
        let folder = std::env::temp_dir().join(format!("vigil-handshake-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join(name(std::process::id()));
        assert_eq!(told(&path), None);

        // What a game has left behind says nothing, and goes.
        fs::write(&path, info_block("1.0", "a.1", false, false)).unwrap();
        assert_eq!(told(&path), None);
        assert!(!path.exists());

        let claim = Claim::take(&folder, "1.0-dev.61", "abc.1", true).unwrap();
        let said = told(&path).expect("held");
        assert_eq!((said.runtime.version.as_str(), said.runtime.build.as_str()), ("1.0-dev.61", "abc.1"));
        assert!(said.runtime.by_mod && !said.runtime.failed && !said.ready);
        claim.ready();
        assert!(told(&path).is_some_and(|t| t.ready && !t.runtime.failed));
        claim.failed("Vigil does not support this Minecraft version.");
        let said = told(&path).unwrap();
        assert!(said.runtime.failed && !said.ready);
        assert_eq!(said.why, "Vigil does not support this Minecraft version.");
        claim.failed(&"long ".repeat(400));
        assert_eq!(told(&path).unwrap().why.len(), SIZE - INFO_SIZE - 2);

        // Not through a link, whoever made it.
        let link = folder.join("link");
        std::os::unix::fs::symlink(&path, &link).unwrap();
        assert_eq!(told(&link), None);

        drop(claim); // As the end of the game does.
        assert_eq!(told(&path), None);
        fs::remove_dir_all(&folder).unwrap();
    }
}
