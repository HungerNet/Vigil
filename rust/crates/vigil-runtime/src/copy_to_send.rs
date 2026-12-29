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

/// A zip file ends at 4 GB: what would go beyond is left out, and the list says so.
const MOST: u64 = 3900 << 20;

/// What goes into a file for whoever is to find a fault. What is empty is left out.
#[derive(Clone, Debug, Default)]
pub struct Parts {
    /// The file.
    pub to: PathBuf,
    pub report: Vec<u8>,
    pub logs: Vec<PathBuf>,
    pub detections: Vec<PathBuf>,
    pub recordings: Vec<PathBuf>,
    /// These go in as they are, with everything that they hold: the folder's name in the file, and what is in it.
    pub whole: Vec<(&'static str, Vec<PathBuf>)>,
    /// The settings, which go in without the user's key.
    pub settings: Option<PathBuf>,
    /// Whether the players keep their names in the recordings.
    pub names: bool,
    /// The user's own folder, which says who they are: it goes out of the logs.
    pub home: Vec<u8>,
}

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
        let recording = recording.to_owned();
        self.work(move |stop, progress| make(&recording, names, stop, progress))
    }

    /// Begins a file with everything that `parts` names, for whoever is to find a fault.
    pub fn start_package(&mut self, parts: Parts) -> bool {
        self.work(move |stop, progress| package(&parts, stop, progress))
    }

    fn work(&mut self, make: impl FnOnce(&AtomicBool, &dyn Fn(i32)) -> io::Result<PathBuf> + Send + 'static) -> bool {
        if matches!(self.state(), CopyState::Working(_)) {
            return false;
        }
        *locked(&self.state) = CopyState::Working(0);
        self.stop = Arc::default();
        let (state, stop) = (self.state.clone(), self.stop.clone());
        let work = move || {
            let progress = |percent| *locked(&state) = CopyState::Working(percent);
            let done = match make(&stop, &progress) {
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

/// The recordings in `folder`, the one that was made last at the end.
pub fn recordings(folder: &Path) -> Vec<PathBuf> {
    files(folder, &[".vtrace"])
}

/// Those in several folders. One that is in two of them, because it could not be moved to its end, counts once.
pub fn all_recordings(folders: &[PathBuf]) -> Vec<PathBuf> {
    let mut seen = std::collections::BTreeSet::new();
    let all = folders.iter().flat_map(|f| recordings(f));
    all.filter(|path| seen.insert(path.file_name().map(ToOwned::to_owned))).collect()
}

fn unreadable(why: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why)
}

/// The files in `folder` that end with one of `ends`, the one that was written last at the end.
pub fn files(folder: &Path, ends: &[&str]) -> Vec<PathBuf> {
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let such = files.filter(|f| ends.iter().any(|end| f.file_name().to_string_lossy().ends_with(end)));
    let mut all: Vec<_> = such.filter_map(|f| Some((f.metadata().ok()?.modified().ok()?, f.path()))).collect();
    all.sort();
    all.into_iter().map(|(_, path)| path).collect()
}

fn size(files: &[PathBuf]) -> u64 {
    files.iter().filter_map(|f| f.metadata().ok()).map(|m| m.len()).sum()
}

/// Writes a file that has its name only when it is whole.
fn whole<T>(to: &Path, write: impl FnOnce(&mut Zip<BufWriter<File>>) -> io::Result<T>) -> io::Result<T> {
    let unfinished = to.with_extension("unfinished");
    let all = || {
        let mut zip = Zip::new(BufWriter::new(File::create(&unfinished)?));
        let out = write(&mut zip)?;
        zip.finish()?;
        std::fs::rename(&unfinished, to)?;
        Ok(out)
    };
    all().inspect_err(|_| {
        let _ = std::fs::remove_file(&unfinished);
    })
}

/// Makes the copy and, when it has no names, the list of who is who; says where the copy is.
fn make(recording: &Path, names: bool, stop: &AtomicBool, progress: &dyn Fn(i32)) -> io::Result<PathBuf> {
    let folder = recording.parent().unwrap_or(Path::new("")).join(FOLDER);
    std::fs::create_dir_all(&folder)?;
    let name = recording.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let copy = folder.join(format!("{name}{}.zip", if names { " - with names" } else { "" }));
    let mut cleaner = if names { Cleaner::that_keeps_names() } else { Cleaner::default() };
    let all = size(&[recording.to_owned()]).max(1);
    whole(&copy, |zip| {
        let mut read_me = Some(if names { READ_ME_WITH_NAMES } else { READ_ME }.as_bytes().to_vec());
        zip.file("READ ME.txt", || Ok(read_me.take()))?;
        clean(zip, recording, "recording.vtrace", &mut cleaner, stop, &|read| progress((read * 100 / all) as i32))
    })?;
    if !names {
        std::fs::write(folder.join(format!("{name} - who is who.txt")), who_is_who(&cleaner))?;
    }
    Ok(copy)
}

/// One recording, without what is nobody's business.
fn clean(
    zip: &mut Zip<BufWriter<File>>,
    recording: &Path,
    name: &str,
    cleaner: &mut Cleaner,
    stop: &AtomicBool,
    read_so_far: &dyn Fn(u64),
) -> io::Result<()> {
    let mut lines = BufReader::new(File::open(recording)?);
    let mut line = Vec::new();
    let mut read = io::Read::take(&mut lines, LONGEST_LINE).read_until(b'\n', &mut line)? as u64;
    if line.last() == Some(&b'\n') {
        line.pop();
    }
    // (Before anything is written: what is no recording gets no place in the file.)
    let mut header = Some(cleaner.header(&parse_header(&line).map_err(unreadable)?));
    zip.file(name, || {
        go_on(stop)?;
        let mut out = match header.take() {
            Some(header) => header,
            None => {
                let mut line = Vec::new();
                let n = io::Read::take(&mut lines, LONGEST_LINE).read_until(b'\n', &mut line)?;
                read += n as u64;
                // (The last line of a game that ended at once may be half a line.)
                if n == 0 || line.pop() != Some(b'\n') {
                    return Ok(None);
                }
                cleaner.frame(&line).map_err(unreadable)?
            }
        };
        read_so_far(read);
        out.push(b'\n');
        Ok(Some(out))
    })
}

fn go_on(stop: &AtomicBool) -> io::Result<()> {
    if stop.load(Ordering::SeqCst) { Err(io::Error::other("the game closed")) } else { Ok(()) }
}

fn who_is_who(cleaner: &Cleaner) -> Vec<u8> {
    let mut who =
        b"Who is who in the copy. Keep this list to yourself: the copy has only the numbers.\r\n\r\n".to_vec();
    for (n, name, _) in cleaner.who() {
        who.extend(format!("Player{n} = ").into_bytes());
        who.extend(name);
        who.extend(b"\r\n");
    }
    who
}

/// `text` without the user's own folder, however its letters are written.
fn without_home(text: &[u8], home: &[u8]) -> Vec<u8> {
    if home.len() < 4 {
        return text.to_vec();
    }
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        if text.len() - i >= home.len() && text[i..i + home.len()].eq_ignore_ascii_case(home) {
            out.push(b'~');
            i += home.len();
        } else {
            out.push(text[i]);
            i += 1;
        }
    }
    out
}

/// Everything in one file. What cannot be read does not keep the rest from being sent: a list says what is missing.
fn package(parts: &Parts, stop: &AtomicBool, progress: &dyn Fn(i32)) -> io::Result<PathBuf> {
    if let Some(folder) = parts.to.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let whole_files = parts.whole.iter().map(|(_, files)| files);
    let kinds = [&parts.logs, &parts.detections, &parts.recordings].into_iter().chain(whole_files);
    let all = kinds.map(|files| size(files)).sum::<u64>().max(1);
    let mut before = 0;
    let mut missing = String::new();
    let mut cleaner = if parts.names { Cleaner::that_keeps_names() } else { Cleaner::default() };
    let name_of = |path: &Path| path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    whole(&parts.to, |zip| {
        if !parts.report.is_empty() {
            let mut report = Some(without_home(&parts.report, &parts.home));
            zip.file("report.txt", || Ok(report.take()))?;
        }
        for (folder, files) in [("logs", &parts.logs), ("detections", &parts.detections)] {
            for path in files {
                let name = format!("{folder}/{}", name_of(path));
                match File::open(path) {
                    Ok(file) => {
                        let mut lines = BufReader::new(file);
                        zip.file(&name, || {
                            go_on(stop)?;
                            let mut line = Vec::new();
                            let n = io::Read::take(&mut lines, LONGEST_LINE).read_until(b'\n', &mut line)?;
                            Ok((n > 0).then(|| without_home(&line, &parts.home)))
                        })?;
                    }
                    Err(why) => missing += &format!("{name}: {why}\r\n"),
                }
                before += size(std::slice::from_ref(path));
                progress((before * 100 / all).min(100) as i32);
            }
        }
        if let Some(Ok(settings)) = parts.settings.as_ref().map(std::fs::read) {
            let mut settings = Some(without_home(&crate::secrets::config(&settings), &parts.home));
            zip.file("settings.json", || Ok(settings.take()))?;
        }
        for path in &parts.recordings {
            let name = format!("recordings/{}", name_of(path));
            if before + size(std::slice::from_ref(path)) > MOST {
                missing += &format!("{name}: there was no room\r\n");
                continue;
            }
            let read_so_far = |read: u64| progress(((before + read) * 100 / all).min(100) as i32);
            match clean(zip, path, &name, &mut cleaner, stop, &read_so_far) {
                Err(why) if why.kind() == io::ErrorKind::InvalidData => {
                    missing += &format!("{name}: cannot be read to its end ({why})\r\n");
                }
                done => done?,
            }
            before += size(std::slice::from_ref(path));
        }
        for (folder, files) in &parts.whole {
            for path in files {
                let name = format!("{folder}/{}", name_of(path));
                if before + size(std::slice::from_ref(path)) > MOST {
                    missing += &format!("{name}: there was no room\r\n");
                    continue;
                }
                match File::open(path) {
                    Ok(mut file) => {
                        zip.file(&name, || {
                            go_on(stop)?;
                            let mut some = Vec::new();
                            let n = io::Read::read_to_end(&mut io::Read::take(&mut file, 1 << 20), &mut some)?;
                            before += n as u64;
                            progress((before * 100 / all).min(100) as i32);
                            Ok((n > 0).then_some(some))
                        })?;
                    }
                    Err(why) => missing += &format!("{name}: {why}\r\n"),
                }
            }
        }
        if !missing.is_empty() {
            let mut missing = Some(std::mem::take(&mut missing).into_bytes());
            zip.file("NOT WHOLE.txt", || Ok(missing.take()))?;
        }
        Ok(())
    })?;
    if !parts.names && !parts.recordings.is_empty() {
        std::fs::write(parts.to.with_extension("who is who.txt"), who_is_who(&cleaner))?;
    }
    Ok(parts.to.clone())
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
        assert_eq!(recordings(&folder), std::slice::from_ref(&path));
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

    #[test]
    fn everything_in_one_file() {
        let folder = std::env::temp_dir().join(format!("vigil-package-{}", std::process::id()));
        let elsewhere = folder.join("elsewhere");
        for (place, name) in [(&folder, "a.vtrace"), (&folder, "b.vtrace"), (&elsewhere, "b.vtrace")] {
            recording(place, name, b"\n");
        }
        recording(&elsewhere, "c.vtrace", b"\nno frame\n");
        std::fs::write(elsewhere.join("d.vtrace"), b"{\"kind\":\"something\"}\n").unwrap();
        std::fs::write(folder.join("vigil.log"), b"loaded from c:\\users\\Annabel\\x.dll\n").unwrap();
        let film = [0, 255, b'\n'].repeat(1 << 20);
        std::fs::write(folder.join("Vigil match 2026-12-29 18.40.05.vfilm"), &film).unwrap();
        let settings = br#"{"settings":{"identity.bordicKey":"the-key"}}"#;
        std::fs::write(folder.join("config.json"), settings).unwrap();
        let recordings = all_recordings(&[folder.clone(), elsewhere, folder.join("missing")]);
        assert_eq!(recordings.len(), 4);
        let parts = Parts {
            to: folder.join("for support").join("all.zip"),
            report: b"a report".to_vec(),
            logs: files(&folder, &[".log", ".log.old"]),
            detections: vec![folder.join("gone.jsonl")],
            recordings,
            whole: vec![("matches", vec![folder.join("Vigil match 2026-12-29 18.40.05.vfilm")])],
            settings: Some(folder.join("config.json")),
            names: false,
            home: b"C:\\Users\\Annabel".to_vec(),
        };
        let mut copy = CopyToSend::default();
        assert!(copy.start_package(parts.clone()));
        assert_eq!(done(&mut copy), CopyState::Done(parts.to.to_string_lossy().into_owned()));
        let bytes = std::fs::read(&parts.to).unwrap();
        let holds = |what: &str| bytes.windows(what.len()).any(|w| w == what.as_bytes());
        for name in [
            "report.txt",
            "logs/vigil.log",
            "recordings/a.vtrace",
            "recordings/b.vtrace",
            "recordings/c.vtrace",
            "NOT WHOLE.txt",
        ] {
            assert!(holds(name), "{name}");
        }
        assert!(!holds("recordings/d.vtrace") && !holds("Annabel"));
        assert!(holds("matches/Vigil match 2026-12-29 18.40.05.vfilm"));
        assert!(holds("settings.json"));
        assert!(!String::from_utf8(crate::secrets::config(settings)).unwrap().contains("the-key"));
        // The same player in each recording has one number.
        let who = std::fs::read_to_string(folder.join("for support").join("all.who is who.txt")).unwrap();
        assert!(who.ends_with("\r\n\r\nPlayer1 = Annabel\r\n"), "{who}");
        assert_eq!(without_home(b"at c:\\users\\annabel\\x", b"C:\\Users\\Annabel"), b"at ~\\x");
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
