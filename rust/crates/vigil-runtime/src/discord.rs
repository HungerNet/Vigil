//! Discord Rich Presence: tells the Discord app on this computer what to show under the player's name (docs/PRIVACY.md).
//!
//! Only while the player has it switched on: before that there is no thread, and nothing looks for Discord. Vigil sends nothing over the internet
//! for it. It writes to the local pipe (on Linux and macOS the socket) that Discord opens for games, and Discord does the rest. What is shown is
//! decided in `game/presence.rs`. None of this is on a tape, and a replay does not start it.
//!
//! The protocol: frames of a number, a length (both 32 bits, little-endian) and JSON. Every command is answered, so one thread that asks and
//! waits is enough.

use crate::{log, paths};
use std::io::{self, Read, Write};
use std::sync::{Condvar, Mutex, Once, PoisonError};
use std::time::Duration;
use vigil_formats::json::{self, Value};

/// Vigil's application in Discord's developer portal (docs/RELEASE_PROCESS.md, §8): its name and its icon are what Discord shows. The number is
/// public. Without one nothing is shown, and `validate_repo.py discord` keeps such a build from being released.
const APPLICATION_ID: &str = "1587236330184638626";
/// With a data folder of its own Vigil is being tested, and tests do not talk to a Discord; but for the one of this, whose value is the
/// application's number.
const ANYWAY: &str = "VIGIL_DISCORD_APPLICATION";

/// The button under what is shown, and what it opens. Discord shows it to everybody but the player.
const BUTTON: (&str, &str) = ("Get Vigil", "https://github.com/HungerNet/Vigil/releases/latest");

/// Discord takes five changes in 20 seconds.
const BETWEEN: Duration = Duration::from_secs(5);
/// It is told again after this time, which shows whether it is still there.
const AGAIN: Duration = Duration::from_secs(30);
/// Discord is looked for again after this time.
const LOOK: Duration = Duration::from_secs(15);
/// An answer comes at once, or Discord hangs.
const ANSWER: Duration = Duration::from_secs(3);
/// Its first answer describes the user and is some kilobytes long.
const LONGEST: usize = 1 << 20;

/// What Discord shows. Lines that are empty are left out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Activity {
    pub details: String,
    pub state: String,
    /// Seconds since 1970; Discord counts from there.
    pub since: i64,
}

#[derive(Debug, Default)]
struct Wanted {
    activity: Option<Activity>,
    /// Goes up with each change.
    change: u64,
}

static WANTED: (Mutex<Wanted>, Condvar) = (Mutex::new(Wanted { activity: None, change: 0 }), Condvar::new());

/// What is to be shown now; `None`: nothing, and Vigil lets go of Discord.
pub fn show(activity: Option<Activity>) {
    static START: Once = Once::new();
    let on = activity.is_some();
    {
        let mut wanted = WANTED.0.lock().unwrap_or_else(PoisonError::into_inner);
        if wanted.activity == activity {
            return;
        }
        wanted.activity = activity;
        wanted.change += 1;
    }
    WANTED.1.notify_all();
    if on {
        START.call_once(start);
    }
}

fn start() {
    let tested = std::env::var_os(paths::DATA_DIR_ENV).is_some_and(|d| !d.is_empty());
    let id = std::env::var(ANYWAY).unwrap_or_else(|_| if tested { "" } else { APPLICATION_ID }.into());
    if id.is_empty() {
        log::write_line(b"vigil", b"discord: this build has no application to show there");
        return;
    }
    let run = move || {
        let _ = std::panic::catch_unwind(|| run(&id));
    };
    let _ = std::thread::Builder::new().name("vigil discord".into()).spawn(run);
}

fn run(id: &str) {
    let mut link: Option<Link<Pipe>> = None;
    let mut told = String::new();
    let mut seen = 0;
    loop {
        let (activity, change) = {
            let wanted = WANTED.0.lock().unwrap_or_else(PoisonError::into_inner);
            (wanted.activity.clone(), wanted.change)
        };
        seen = seen.max(change);
        let rest = match (&activity, &mut link) {
            // (Letting go of the pipe takes the activity away as well; asking first does it at once.)
            (None, Some(there)) => {
                let _ = there.show(None);
                say(&mut told, "discord: taken away, as \"Show Vigil on Discord\" is off".into());
                link = None;
                Duration::ZERO
            }
            (None, None) => Duration::MAX,
            (Some(activity), Some(there)) => match there.show(Some(activity)) {
                Ok(None) => {
                    say(
                        &mut told,
                        format!("discord: accepted {:?}, {:?}; {}", activity.details, activity.state, there.answered),
                    );
                    BETWEEN
                }
                Ok(Some(why)) => {
                    say(&mut told, format!("discord: not shown ({why})"));
                    BETWEEN
                }
                Err(why) => {
                    say(&mut told, format!("discord: the connection ended ({why})"));
                    link = None;
                    LOOK
                }
            },
            (Some(_), None) => match Pipe::find().and_then(|pipe| Link::open(pipe, id)) {
                Ok(there) => {
                    let pid = std::process::id();
                    say(
                        &mut told,
                        format!("discord: connected as application {id}, process {pid}; {}", there.answered),
                    );
                    link = Some(there);
                    Duration::ZERO
                }
                Err(why) => {
                    say(&mut told, format!("discord: not connected ({why})"));
                    LOOK
                }
            },
        };
        wait(rest, link.is_some(), seen);
    }
}

/// Waits `rest`, less if it is switched off meanwhile; and with a connection on to the next change, or until it is time to tell it again.
fn wait(rest: Duration, connected: bool, seen: u64) {
    if rest.is_zero() {
        return;
    }
    let nothing_new = |w: &mut Wanted| w.change == seen;
    let wanted = WANTED.0.lock().unwrap_or_else(PoisonError::into_inner);
    if rest == Duration::MAX {
        drop(WANTED.1.wait_while(wanted, nothing_new).unwrap_or_else(PoisonError::into_inner));
        return;
    }
    let on = |w: &mut Wanted| w.activity.is_some();
    let (wanted, over) = WANTED.1.wait_timeout_while(wanted, rest, on).unwrap_or_else(PoisonError::into_inner);
    if over.timed_out() && connected {
        drop(WANTED.1.wait_timeout_while(wanted, AGAIN - rest, nothing_new).unwrap_or_else(PoisonError::into_inner));
    }
}

/// Into the log, unless it was the last thing said: Discord may be closed for hours.
fn say(told: &mut String, line: String) {
    if *told != line {
        log::write_line(b"vigil", line.as_bytes());
        *told = line;
    }
}

// ── The protocol ───────────────────────────────────────────────────────────────────────────────

mod op {
    pub const HANDSHAKE: u32 = 0;
    pub const FRAME: u32 = 1;
    pub const CLOSE: u32 = 2;
    pub const PING: u32 = 3;
    pub const PONG: u32 = 4;
}

fn bad(why: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why.into())
}

#[derive(Debug)]
struct Link<S> {
    to: S,
    asked: u64,
    /// What its last answer said, for the log.
    answered: String,
}

impl<S: Read + Write> Link<S> {
    fn open(to: S, id: &str) -> io::Result<Link<S>> {
        let mut link = Link { to, asked: 0, answered: String::new() };
        let mut hello = Value::object();
        hello.set("v", Value::num(1));
        hello.set("client_id", Value::str(id));
        link.write(op::HANDSHAKE, &json::write(&hello, -1))?;
        let answer = link.answer()?;
        if answer.get("evt").as_bytes() != b"READY" {
            return Err(bad("an unexpected first answer"));
        }
        // (It names the user as well: not for a log.)
        link.answered = format!("its edition: {}", word(answer.get("data").get("config").get("environment")));
        Ok(link)
    }

    /// Why Discord does not take it, if it does not.
    fn show(&mut self, activity: Option<&Activity>) -> io::Result<Option<String>> {
        self.asked += 1;
        let nonce = self.asked.to_string();
        self.write(op::FRAME, &json::write(&command(activity, &nonce), -1))?;
        loop {
            let answer = self.answer()?;
            // (What else it says is not for this command.)
            if answer.get("nonce").as_bytes() != nonce.as_bytes() {
                continue;
            }
            if answer.get("evt").as_bytes() == b"ERROR" {
                return Ok(Some(message(answer.get("data"))));
            }
            let shown = answer.get("data");
            self.answered =
                format!("it calls it {}, application {}", word(shown.get("name")), word(shown.get("application_id")));
            return Ok(None);
        }
    }

    fn write(&mut self, op: u32, body: &[u8]) -> io::Result<()> {
        let mut frame = Vec::with_capacity(8 + body.len());
        frame.extend_from_slice(&op.to_le_bytes());
        frame.extend_from_slice(&(body.len() as u32).to_le_bytes());
        frame.extend_from_slice(body);
        // In one piece: Discord reads a frame at once.
        self.to.write_all(&frame)
    }

    fn answer(&mut self) -> io::Result<Value> {
        loop {
            let mut head = [0u8; 8];
            self.to.read_exact(&mut head)?;
            let number = |at: usize| u32::from_le_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
            let (op, length) = (number(0), number(4) as usize);
            if length > LONGEST {
                return Err(bad("an answer that is too long"));
            }
            let mut body = vec![0u8; length];
            self.to.read_exact(&mut body)?;
            match op {
                op::PING => self.write(op::PONG, &body)?,
                op::FRAME | op::CLOSE => {
                    let said = json::parse(&body).map_err(|_| bad("an answer that is not JSON"))?;
                    if op == op::CLOSE {
                        return Err(bad(message(&said)));
                    }
                    return Ok(said);
                }
                _ => {}
            }
        }
    }
}

/// A name in its answer, for the log.
fn word(v: &Value) -> String {
    let words = String::from_utf8_lossy(v.as_bytes()).into_owned();
    if words.is_empty() { "(not said)".into() } else { words.chars().filter(|c| !c.is_control()).take(60).collect() }
}

/// Its own words, for the log.
fn message(v: &Value) -> String {
    let words = String::from_utf8_lossy(v.get("message").as_bytes()).into_owned();
    let words: String = words.chars().filter(|c| !c.is_control()).take(120).collect();
    if words.is_empty() { "refused".into() } else { words }
}

fn command(activity: Option<&Activity>, nonce: &str) -> Value {
    let mut args = Value::object();
    args.set("pid", Value::num(f64::from(std::process::id())));
    if let Some(a) = activity {
        let mut shown = Value::object();
        for (key, text) in [("details", &a.details), ("state", &a.state)] {
            // (Discord refuses a line shorter than two characters or longer than 128.)
            if text.chars().count() >= 2 {
                shown.set(key, Value::str(text.chars().take(128).collect::<String>()));
            }
        }
        let mut times = Value::object();
        times.set("start", Value::num(a.since as f64));
        shown.set("timestamps", times);
        let mut button = Value::object();
        button.set("label", Value::str(BUTTON.0));
        button.set("url", Value::str(BUTTON.1));
        let mut buttons = Value::array();
        buttons.push(button);
        shown.set("buttons", buttons);
        args.set("activity", shown);
    }
    let mut v = Value::object();
    v.set("cmd", Value::str("SET_ACTIVITY"));
    v.set("args", args);
    v.set("nonce", Value::str(nonce));
    v
}

// ── The way to Discord ─────────────────────────────────────────────────────────────────────────

/// Discord takes the first of ten names that is free: a second one, such as its beta, the next.
const NAMES: u32 = 10;

/// Reading ends after [`ANSWER`].
#[cfg(windows)]
#[derive(Debug)]
struct Pipe(std::fs::File);

#[cfg(windows)]
impl Pipe {
    fn find() -> io::Result<Pipe> {
        let mut why = io::Error::new(io::ErrorKind::NotFound, "Discord is not running");
        for n in 0..NAMES {
            let name = format!(r"\\.\pipe\discord-ipc-{n}");
            match std::fs::OpenOptions::new().read(true).write(true).open(name) {
                Ok(pipe) => return Ok(Pipe(pipe)),
                // It is there, but does not let Vigil in: it runs as administrator, or has no place free.
                Err(e) if e.kind() != io::ErrorKind::NotFound => why = e,
                Err(_) => {}
            }
        }
        Err(why)
    }
}

#[cfg(windows)]
impl Read for Pipe {
    fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
        // A pipe opened like a file has no time limit of its own.
        let until = std::time::Instant::now() + ANSWER;
        while crate::sys::win::pipe_holds(&self.0)? == 0 {
            if std::time::Instant::now() >= until {
                return Err(io::ErrorKind::TimedOut.into());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        self.0.read(to)
    }
}

#[cfg(windows)]
impl Write for Pipe {
    fn write(&mut self, from: &[u8]) -> io::Result<usize> {
        self.0.write(from)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(not(windows))]
type Pipe = std::os::unix::net::UnixStream;

#[cfg(not(windows))]
trait Find: Sized {
    fn find() -> io::Result<Self>;
}

#[cfg(not(windows))]
impl Find for Pipe {
    fn find() -> io::Result<Pipe> {
        let folders = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"].iter().filter_map(std::env::var_os);
        find_in(folders.map(Into::into).chain([std::path::PathBuf::from("/tmp")]))
    }
}

#[cfg(not(windows))]
fn find_in(folders: impl Iterator<Item = std::path::PathBuf>) -> io::Result<Pipe> {
    // Its own folder, and those of its packages for Flatpak and Snap.
    const PACKAGES: [&str; 4] =
        ["", "app/com.discordapp.Discord", ".flatpak/com.discordapp.Discord/xdg-run", "snap.discord"];
    for folder in folders {
        for package in PACKAGES {
            for n in 0..NAMES {
                if let Ok(pipe) = Pipe::connect(folder.join(package).join(format!("discord-ipc-{n}"))) {
                    pipe.set_read_timeout(Some(ANSWER))?;
                    pipe.set_write_timeout(Some(ANSWER))?;
                    return Ok(pipe);
                }
            }
        }
    }
    Err(io::Error::new(io::ErrorKind::NotFound, "Discord is not running"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(op: u32, body: &str) -> Vec<u8> {
        [&op.to_le_bytes()[..], &(body.len() as u32).to_le_bytes()[..], body.as_bytes()].concat()
    }

    /// A Discord that has its answers ready.
    #[derive(Debug, Default)]
    struct Ready {
        says: io::Cursor<Vec<u8>>,
        heard: Vec<u8>,
    }
    impl Read for Ready {
        fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
            self.says.read(to)
        }
    }
    impl Write for Ready {
        fn write(&mut self, from: &[u8]) -> io::Result<usize> {
            self.heard.write(from)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    fn ready(says: &[Vec<u8>]) -> Ready {
        Ready { says: io::Cursor::new(says.concat()), heard: Vec::new() }
    }
    fn heard(mut all: &[u8]) -> Vec<(u32, String)> {
        let mut out = Vec::new();
        while !all.is_empty() {
            let number = |at: usize| u32::from_le_bytes(all[at..at + 4].try_into().unwrap());
            let end = 8 + number(4) as usize;
            out.push((number(0), String::from_utf8(all[8..end].to_vec()).unwrap()));
            all = &all[end..];
        }
        out
    }

    const HELLO: &str = r#"{"cmd":"DISPATCH","evt":"READY","data":{"v":1},"nonce":null}"#;

    #[test]
    fn it_says_hello_shows_and_takes_away() {
        let says = [
            frame(op::FRAME, HELLO),
            frame(op::PING, "{}"),
            frame(op::FRAME, r#"{"cmd":"DISPATCH","evt":"OTHER","nonce":null}"#),
            frame(op::FRAME, r#"{"cmd":"SET_ACTIVITY","evt":null,"nonce":"1"}"#),
            frame(op::FRAME, r#"{"cmd":"SET_ACTIVITY","evt":null,"nonce":"2"}"#),
        ];
        let mut link = Link::open(ready(&says), "42").unwrap();
        let shown = Activity { details: "Minecraft 1.8.9".into(), state: String::new(), since: 1_700_000_000 };
        assert_eq!(link.show(Some(&shown)).unwrap(), None);
        assert_eq!(link.show(None).unwrap(), None);
        let pid = std::process::id();
        let expect = [
            (op::HANDSHAKE, r#"{"v":1,"client_id":"42"}"#.to_string()),
            (
                op::FRAME,
                format!(
                    r#"{{"cmd":"SET_ACTIVITY","args":{{"pid":{pid},"activity":{{"details":"Minecraft 1.8.9","timestamps":{{"start":1700000000}},"buttons":[{{"label":"Get Vigil","url":"https://github.com/HungerNet/Vigil/releases/latest"}}]}}}},"nonce":"1"}}"#
                ),
            ),
            (op::PONG, "{}".to_string()),
            (op::FRAME, format!(r#"{{"cmd":"SET_ACTIVITY","args":{{"pid":{pid}}},"nonce":"2"}}"#)),
        ];
        let told: Vec<_> = heard(&link.to.heard).into_iter().map(|(op, s)| (op, s.replace(": ", ":"))).collect();
        assert_eq!(told, expect);
    }

    #[test]
    fn a_refusal_and_nonsense_end_well() {
        let refused = [frame(op::CLOSE, r#"{"code":4000,"message":"Invalid Client ID"}"#)];
        assert_eq!(Link::open(ready(&refused), "42").unwrap_err().to_string(), "Invalid Client ID");
        for says in
            [frame(op::FRAME, "<html>"), frame(op::FRAME, "{}"), vec![1, 0, 0], [[1, 0, 0, 0], [255; 4]].concat()]
        {
            assert!(Link::open(ready(&[says]), "42").is_err());
        }
        // A command that it does not take is no reason to connect again.
        let says = [
            frame(op::FRAME, HELLO),
            frame(
                op::FRAME,
                r#"{"evt":"ERROR","data":{"code":4000,"message":"child \"activity\" fails"},"nonce":"1"}"#,
            ),
        ];
        let mut link = Link::open(ready(&says), "42").unwrap();
        assert_eq!(link.show(Some(&Activity::default())).unwrap().unwrap(), "child \"activity\" fails");
        assert!(link.show(None).is_err(), "it is gone");
    }

    #[test]
    fn no_line_is_too_long_or_too_short() {
        let a = Activity { details: "\u{e9}".repeat(200), state: "x".into(), since: 0 };
        let v = command(Some(&a), "1");
        let shown = v.get("args").get("activity");
        assert_eq!(String::from_utf8_lossy(shown.get("details").as_bytes()).chars().count(), 128);
        assert!(shown.find("state").is_none());
    }

    /// Discord in Flatpak, which quits.
    #[cfg(unix)]
    #[test]
    fn it_finds_the_socket() {
        use std::os::unix::net::UnixListener;
        // (Not temp_dir(): on macOS it is so long that the socket's path would be over the limit of 104 bytes.)
        let dir = std::path::Path::new("/tmp").join(format!("vigil-discord-{}", std::process::id()));
        let package = dir.join("app/com.discordapp.Discord");
        std::fs::create_dir_all(&package).unwrap();
        assert!(find_in([dir.clone()].into_iter()).is_err());
        let socket = UnixListener::bind(package.join("discord-ipc-1")).unwrap();
        let discord = std::thread::spawn(move || {
            let (mut to, _) = socket.accept().unwrap();
            let mut head = [0; 8];
            to.read_exact(&mut head).unwrap();
            let mut body = vec![0; u32::from_le_bytes(head[4..].try_into().unwrap()) as usize];
            to.read_exact(&mut body).unwrap();
            to.write_all(&frame(op::FRAME, HELLO)).unwrap();
        });
        let mut link = Link::open(find_in([dir.clone()].into_iter()).unwrap(), "42").unwrap();
        discord.join().unwrap();
        assert!(link.show(Some(&Activity::default())).is_err(), "it has quit");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
