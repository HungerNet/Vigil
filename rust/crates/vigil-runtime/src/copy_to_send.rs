//! "Make a copy to send" (Status, Diagnostics): a recording without chat or the server's address, and without names unless the
//! user wants them in it, packed small enough to be attached to a message (`vigil_formats::share`). Vigil sends nothing itself: whoever recorded it does, if they want to.
//!
//! It is made beside the game, on a thread of its own, and never is in the memory as a whole.

use std::fs::File;
use std::io::{self, BufRead, BufReader, BufWriter};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use vigil_app::host::CopyState;
use vigil_formats::share::Cleaner;
use vigil_formats::trace::parse_header;
use vigil_formats::zip::Zip;

/// Within the folder with the recordings.
pub const FOLDER: &str = "to send";
/// No line of a recording is as long as this (bytes): another file is not read to its end.
const LONGEST_LINE: u64 = 16 << 20;

const READ_ME: &str = "A recording of a session with Vigil (https://github.com/HungerNet/Vigil).\r
\r
It is for finding out how cheats look, and where Vigil is wrong. It holds what Vigil saw: where the players nearby were and looked, how they\r
moved, their hits and what they held.\r
\r
Vigil has left out of this copy:\r
- names and accounts: everybody is \"Player1\", \"Player2\" and so on;\r
- the chat;\r
- the server's address, unless it was Hypixel, and the time of day.\r
\r
Whoever sends it can say who cheated and with what (\"Player3 used KillAura\"), and who certainly did not. Who is who is in a file that stayed\r
on their computer, beside this copy.\r
";
const READ_ME_WITH_NAMES: &str = "A recording of a session with Vigil (https://github.com/HungerNet/Vigil).\r
\r
It is for finding out how cheats look, and where Vigil is wrong. It holds what Vigil saw: where the players nearby were and looked, how they\r
moved, their hits and what they held.\r
\r
IT HOLDS THE NAMES OF ALL PLAYERS, because whoever made it wanted that. Do not put it on a public page.\r
\r
Vigil has left out of this copy:\r
- the numbers of their accounts;\r
- the chat;\r
- the server's address, unless it was Hypixel, and the time of day.\r
";

#[derive(Debug, Default)]
pub struct CopyToSend {
    state: Arc<Mutex<CopyState>>,
    stop: Arc<AtomicBool>,
    job: Option<JoinHandle<()>>,
}

fn locked(state: &Mutex<CopyState>) -> MutexGuard<'_, CopyState> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

impl CopyToSend {
    pub fn state(&self) -> CopyState {
        let state = locked(&self.state).clone();
        // A thread that ended without a word has failed.
        if matches!(state, CopyState::Working(_)) && self.job.as_ref().is_none_or(JoinHandle::is_finished) {
            return match locked(&self.state).clone() {
                CopyState::Working(_) => CopyState::Failed("it ended early".into()),
                done => done,
            };
        }
        state
    }

    /// Begins a copy of `recording`, with the players' names or without; not while another one is made.
    pub fn start(&mut self, recording: &Path, names: bool) -> bool {
        if matches!(self.state(), CopyState::Working(_)) {
            return false;
        }
        *locked(&self.state) = CopyState::Working(0);
        self.stop = Arc::default();
        let (state, stop, recording) = (self.state.clone(), self.stop.clone(), recording.to_owned());
        let work = move || {
            let progress = |percent| *locked(&state) = CopyState::Working(percent);
            let done = match make(&recording, names, &stop, &progress) {
                Ok(copy) => CopyState::Done(copy.to_string_lossy().into_owned()),
                Err(why) => CopyState::Failed(why.to_string()),
            };
            *locked(&state) = done;
        };
        match std::thread::Builder::new().name("vigil-copy".into()).spawn(work) {
            Ok(job) => self.job = Some(job),
            Err(why) => *locked(&self.state) = CopyState::Failed(why.to_string()),
        }
        self.job.is_some()
    }

    /// The game ends: a copy that is not done stays without its name.
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(job) = self.job.take() {
            let _ = job.join();
        }
    }
}

/// The recording that was made last, of those in `folder`.
pub fn newest(folder: &Path) -> Option<PathBuf> {
    let files = std::fs::read_dir(folder).ok()?.flatten();
    let recordings = files.filter(|f| f.path().extension().is_some_and(|e| e == "vtrace"));
    recordings.filter_map(|f| Some((f.metadata().ok()?.modified().ok()?, f.path()))).max().map(|(_, path)| path)
}

fn unreadable(why: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why)
}

/// Makes the copy and, when it has no names, the list of who is who; says where the copy is.
fn make(recording: &Path, names: bool, stop: &AtomicBool, progress: &dyn Fn(i32)) -> io::Result<PathBuf> {
    let folder = recording.parent().unwrap_or(Path::new("")).join(FOLDER);
    std::fs::create_dir_all(&folder)?;
    let mut name = recording.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    if names {
        name.push_str(" - with names");
    }
    let (copy, unfinished) = (folder.join(format!("{name}.zip")), folder.join(format!("{name}.unfinished")));
    let who = write_to(&unfinished, recording, names, stop, progress).inspect_err(|_| {
        let _ = std::fs::remove_file(&unfinished);
    })?;
    if !names {
        std::fs::write(folder.join(format!("{name} - who is who.txt")), who)?;
    }
    std::fs::rename(&unfinished, &copy)?;
    Ok(copy)
}

fn write_to(
    to: &Path,
    recording: &Path,
    names: bool,
    stop: &AtomicBool,
    progress: &dyn Fn(i32),
) -> io::Result<Vec<u8>> {
    let file = File::open(recording)?;
    let all = file.metadata()?.len().max(1);
    let mut lines = BufReader::new(file);
    let mut zip = Zip::new(BufWriter::new(File::create(to)?));
    let mut read_me = Some(if names { READ_ME_WITH_NAMES } else { READ_ME }.as_bytes().to_vec());
    zip.file("READ ME.txt", || Ok(read_me.take()))?;
    let mut cleaner = if names { Cleaner::that_keeps_names() } else { Cleaner::default() };
    let (mut read, mut first) = (0u64, true);
    zip.file("recording.vtrace", || {
        if stop.load(Ordering::SeqCst) {
            return Err(io::Error::other("the game closed"));
        }
        let mut line = Vec::new();
        let n = io::Read::take(&mut lines, LONGEST_LINE).read_until(b'\n', &mut line)?;
        read += n as u64;
        // (The last line of a game that ended at once may be half a line.)
        if n == 0 || line.pop() != Some(b'\n') && !first {
            return Ok(None);
        }
        progress((read * 100 / all) as i32);
        let mut out = if std::mem::replace(&mut first, false) {
            cleaner.header(&parse_header(&line).map_err(unreadable)?)
        } else {
            cleaner.frame(&line).map_err(unreadable)?
        };
        out.push(b'\n');
        Ok(Some(out))
    })?;
    zip.finish()?;
    let mut who =
        b"Who is who in the copy. Keep this list to yourself: the copy has only the numbers.\r\n\r\n".to_vec();
    for (n, name, _) in cleaner.who() {
        who.extend(format!("Player{n} = ").into_bytes());
        who.extend(name);
        who.extend(b"\r\n");
    }
    Ok(who)
}

#[cfg(test)]
mod tests {
    use super::*;
    use vigil_formats::trace::{PlayerFrame, TraceHeader, WorldFrame, frame_line, header_line};

    fn recording(folder: &Path, name: &str, end: &[u8]) -> PathBuf {
        std::fs::create_dir_all(folder).unwrap();
        let someone = PlayerFrame { entity_id: 4, name: b"Annabel".to_vec(), ..PlayerFrame::default() };
        let frame = WorldFrame { players: vec![someone], chat: vec![b"hello".to_vec()], ..WorldFrame::default() };
        let mut all = header_line(&TraceHeader { note: b"mc.hypixel.net".to_vec(), ..TraceHeader::default() });
        for tick in 0..50 {
            all.push(b'\n');
            all.extend(frame_line(&WorldFrame { tick, ..frame.clone() }));
        }
        all.extend(end);
        let path = folder.join(name);
        std::fs::write(&path, all).unwrap();
        path
    }

    fn done(copy: &mut CopyToSend) -> CopyState {
        copy.job.take().unwrap().join().unwrap();
        locked(&copy.state).clone()
    }

    #[test]
    fn a_copy_and_a_list_of_who_is_who() {
        let folder = std::env::temp_dir().join(format!("vigil-copy-{}", std::process::id()));
        let path = recording(&folder, "trace-20261225-120000.vtrace", b"\n{\"t\":50,\"pl\":[{\"half a li");
        assert_eq!(newest(&folder), Some(path.clone()));
        let mut copy = CopyToSend::default();
        assert_eq!(copy.state(), CopyState::Idle);
        assert!(copy.start(&path, false));
        let CopyState::Done(zip) = done(&mut copy) else { panic!("{:?}", copy.state()) };
        let to_send = folder.join(FOLDER);
        assert_eq!(Path::new(&zip), to_send.join("trace-20261225-120000.zip"));
        let who = std::fs::read_to_string(to_send.join("trace-20261225-120000 - who is who.txt")).unwrap();
        assert!(who.ends_with("\r\n\r\nPlayer1 = Annabel\r\n"), "{who}");
        assert!(std::fs::metadata(&zip).unwrap().len() > 500);
        // With names there is nothing to look up; and it is a file of its own.
        assert!(copy.start(&path, true));
        let CopyState::Done(named) = done(&mut copy) else { panic!("{:?}", copy.state()) };
        assert_eq!(Path::new(&named), to_send.join("trace-20261225-120000 - with names.zip"));
        // What is no recording leaves nothing behind.
        let other = folder.join("other.vtrace");
        std::fs::write(&other, b"{\"kind\":\"something\"}\n").unwrap();
        assert!(copy.start(&other, false));
        assert!(matches!(done(&mut copy), CopyState::Failed(why) if why == "not a Vigil trace"));
        assert_eq!(std::fs::read_dir(&to_send).unwrap().count(), 3);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
