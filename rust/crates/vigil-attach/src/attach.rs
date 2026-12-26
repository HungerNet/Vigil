//! Finds the player's games, and has the Java of one start Vigil.

use crate::{game, protocol, sys};
use std::fs;
use std::io::{Read, Write};
#[cfg(target_os = "linux")]
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use vigil_handshake::elsewhere::{self, Told};

/// How long a Java may take to open its socket. (A game that loads a world lets it wait.)
const SOCKET: Duration = Duration::from_secs(20);
/// How long it may take to start the file.
const ANSWER: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Game {
    pub pid: u32,
    pub said: game::Said,
}

/// The games of this user that run now.
#[cfg(target_os = "linux")]
pub fn games() -> Vec<Game> {
    let processes = fs::read_dir("/proc").into_iter().flatten().flatten();
    let mut all: Vec<Game> = processes
        .filter_map(|p| {
            let pid = p.file_name().to_str()?.parse().ok()?;
            if p.metadata().ok()?.uid() != sys::user() {
                return None;
            }
            let line = fs::read(p.path().join("cmdline")).ok()?;
            let parts: Vec<&str> = line.split(|b| *b == 0).filter_map(|a| std::str::from_utf8(a).ok()).collect();
            // (A program that starts the game and stays, such as gamescope, has the game's whole line behind its own.)
            if !Path::new(parts.first()?).file_name()?.to_str()?.starts_with("java") {
                return None;
            }
            Some(Game { pid, said: game::said(parts)? })
        })
        .collect();
    all.sort_by_key(|g| g.pid);
    all
}

/// The games of this user that run now.
#[cfg(not(target_os = "linux"))]
pub fn games() -> Vec<Game> {
    let user = sys::user().to_string();
    let Ok(all) = std::process::Command::new("/bin/ps").args(["-ww", "-U", &user, "-o", "pid=,command="]).output()
    else {
        return Vec::new();
    };
    // (Words that a path with spaces falls apart into do no harm: a game's class and version have none.)
    let of = |line: &str| {
        let (pid, command) = line.trim().split_once(' ')?;
        Some(Game { pid: pid.parse().ok()?, said: game::said(command.split_whitespace())? })
    };
    String::from_utf8_lossy(&all.stdout).lines().filter_map(of).collect()
}

/// Has the Java of this process start Vigil's file. `options`: what [`protocol::start`] says.
pub fn start(pid: u32, file: &Path, options: &str) -> Result<(), String> {
    let file = file.canonicalize().map_err(|e| format!("{}: {e}", file.display()))?;
    #[cfg(target_os = "linux")]
    let file = where_it_sees(pid, &file)?;
    // (Java ends the file's name at the first "=".)
    let file =
        file.to_str().filter(|f| !f.contains('=')).ok_or("the file's folder has a name that Java cannot be told")?;
    let place = Place::of(pid)?;
    let mut socket = connect(pid, &place)?;
    let said = |e: std::io::Error| format!("the game's Java broke off: {e}");
    socket.set_read_timeout(Some(ANSWER)).map_err(said)?;
    socket.write_all(&protocol::start(file, options)).map_err(said)?;
    let mut answer = Vec::new();
    socket.read_to_end(&mut answer).map_err(said)?;
    protocol::started(&String::from_utf8_lossy(&answer))
}

/// The file as the game sees it. A launcher from Flatpak keeps its games in a container with folders of its own: there the file is brought in, into the
/// container's folder for temporary files. Nothing else of it is touched.
#[cfg(target_os = "linux")]
fn where_it_sees(pid: u32, file: &Path) -> Result<PathBuf, String> {
    let folders = |of: &str| fs::read_link(format!("/proc/{of}/ns/mnt")).ok();
    if folders("self") == folders(&pid.to_string()) {
        return Ok(file.to_path_buf());
    }
    let root = PathBuf::from(format!("/proc/{pid}/root"));
    let inside = |path: &Path| root.join(path.strip_prefix("/").unwrap_or(path));
    let vigil = fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    if fs::read(inside(file)).is_ok_and(|there| there == vigil) {
        return Ok(file.to_path_buf());
    }
    // (A name for each game: an earlier one may have its file open.)
    let to = PathBuf::from(format!("/tmp/Vigil-Inject-{pid}.jar"));
    let there = inside(&to);
    let _ = fs::remove_file(&there);
    let new = fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&there);
    let written = new.and_then(|mut f| f.write_all(&vigil));
    written.map(|()| to).map_err(|e| format!("the game runs in a container that Vigil cannot reach: {e}"))
}

/// What the Vigil in this process says of itself.
pub fn vigil_in(pid: u32) -> Option<Told> {
    #[cfg(target_os = "linux")]
    let (folder, own) = {
        let status = fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
        (PathBuf::from(format!("/proc/{pid}/root/tmp")), own_number(&status).unwrap_or(pid))
    };
    #[cfg(not(target_os = "linux"))]
    let (folder, own) = (vigil_handshake::unix::meeting_folder(), pid);
    elsewhere::told(&folder.join(elsewhere::name(own)))
}

/// Where a Java and its tools meet.
#[derive(Debug)]
struct Place {
    /// The socket that Java opens.
    socket: PathBuf,
    /// The files that tell it to, either of them: Java looks for the first in its own folder.
    asks: Vec<PathBuf>,
}

impl Place {
    /// Linux: a game in a container has a folder and a number of its own there, which `/proc` knows.
    #[cfg(target_os = "linux")]
    fn of(pid: u32) -> Result<Place, String> {
        let status = fs::read_to_string(format!("/proc/{pid}/status")).map_err(|_| "this game is no longer open")?;
        if !listens(&status) {
            return Err("this program is not prepared for tools (no Java, or one with -Xrs)".into());
        }
        let own = own_number(&status).unwrap_or(pid);
        let tmp = PathBuf::from(format!("/proc/{pid}/root/tmp"));
        let ask = format!(".attach_pid{own}");
        Ok(Place {
            socket: tmp.join(format!(".java_pid{own}")),
            asks: vec![PathBuf::from(format!("/proc/{pid}/cwd")).join(&ask), tmp.join(&ask)],
        })
    }

    /// Elsewhere a Java is known by the file in which it counts for its tools. Some launchers' settings leave that out: then by its line, which
    /// says that it is a game, and nothing of the signal. Anything else is left alone.
    #[cfg(not(target_os = "linux"))]
    fn of(pid: u32) -> Result<Place, String> {
        let tmp = vigil_handshake::unix::meeting_folder();
        let counts = fs::read_dir(&tmp).into_iter().flatten().flatten().any(|d| {
            d.file_name().to_string_lossy().starts_with("hsperfdata_") && d.path().join(pid.to_string()).is_file()
        });
        let known = || games().iter().any(|g| g.pid == pid && !g.said.deaf);
        if !counts && !known() {
            return Err("this program is not prepared for tools (no Java, or one that does not say so)".into());
        }
        Ok(Place { socket: tmp.join(format!(".java_pid{pid}")), asks: vec![tmp.join(format!(".attach_pid{pid}"))] })
    }
}

/// Whether the program has something ready for the signal with which Java is asked. Any other program would end of it.
#[cfg(any(target_os = "linux", test))]
fn listens(status: &str) -> bool {
    let caught = status.lines().find_map(|l| l.strip_prefix("SigCgt:")).map(str::trim);
    caught.and_then(|mask| u64::from_str_radix(mask, 16).ok()).is_some_and(|mask| mask >> 2 & 1 == 1)
}

/// The process's number where it runs: the last one of them.
#[cfg(any(target_os = "linux", test))]
fn own_number(status: &str) -> Option<u32> {
    status.lines().find_map(|l| l.strip_prefix("NSpid:"))?.split_whitespace().last()?.parse().ok()
}

fn connect(pid: u32, place: &Place) -> Result<UnixStream, String> {
    // Only one that is this user's own: anybody may put a file into the common folder.
    let ours = |m: &fs::Metadata| m.uid() == sys::user() && m.file_type().is_socket();
    let open =
        || fs::symlink_metadata(&place.socket).ok().filter(ours).and_then(|_| UnixStream::connect(&place.socket).ok());
    if let Some(socket) = open() {
        return Ok(socket); // another tool has asked before
    }
    let asked = place.asks.iter().find(|f| fs::OpenOptions::new().write(true).create_new(true).open(f).is_ok());
    let Some(asked) = asked else { return Err("the game's folder cannot be written to".into()) };
    let began = Instant::now();
    let mut socket = None;
    if sys::ask_java(pid) {
        while socket.is_none() && began.elapsed() < SOCKET {
            std::thread::sleep(Duration::from_millis(100));
            socket = open();
        }
    }
    let _ = fs::remove_file(asked);
    socket.ok_or_else(|| "the game's Java does not answer (-XX:+DisableAttachMechanism?)".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_program_that_listens_is_asked() {
        assert!(listens("Name:\tjava\nSigCgt:\t2000000181005ccf\n"));
        assert!(!listens("Name:\tcat\nSigCgt:\t0000000000000000\n") && !listens("") && !listens("SigCgt:\t?"));
    }

    #[test]
    fn the_number_in_the_container_counts() {
        assert_eq!(own_number("Pid:\t4711\nNSpid:\t4711\t12\n"), Some(12));
        assert_eq!((own_number("NSpid:\t4711\n"), own_number("Pid:\t1\n")), (Some(4711), None));
    }

    /// This very program has nothing ready for the signal. It would end if it were asked.
    #[test]
    fn what_is_no_java_is_left_alone() {
        let error = start(std::process::id(), Path::new("/"), "").unwrap_err();
        assert!(error.contains("not prepared"), "{error}");
        assert!(games().iter().all(|g| g.pid != std::process::id()));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_game_with_the_same_folders_sees_the_same_file() {
        assert_eq!(
            where_it_sees(std::process::id(), Path::new("/a b/Vigil.jar")).unwrap(),
            Path::new("/a b/Vigil.jar")
        );
    }
}
