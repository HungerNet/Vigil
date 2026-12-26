//! The language of X11, which every Linux desktop understands (those with Wayland through XWayland), as far as Vigil speaks it: its window
//! outside the game (vigil-inject), and the mod that waits for its key. Vigil speaks to the display itself, without its library: vigil-inject
//! needs nothing from the system, and in the game an error of that library would end the game. What is said is described in the X Window System
//! Protocol (X11R7.7); the numbers of the requests are its.

use std::fs;
use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;

// ── The words ────────────────────────────────────────────────────────────────────────────────

/// A request: its number, its second byte, and what follows. The length, in words of four bytes, is filled in at the end.
#[derive(Debug)]
pub struct Say(pub Vec<u8>);

impl Say {
    pub fn new(number: u8, second: u8) -> Say {
        Say(vec![number, second, 0, 0])
    }
    pub fn b(mut self, bytes: &[u8]) -> Say {
        self.0.extend_from_slice(bytes);
        self
    }
    pub fn u16(self, v: u16) -> Say {
        self.b(&v.to_le_bytes())
    }
    pub fn i16(self, v: i32) -> Say {
        self.b(&(v as i16).to_le_bytes())
    }
    pub fn u32(self, v: u32) -> Say {
        self.b(&v.to_le_bytes())
    }
    pub fn done(mut self) -> Vec<u8> {
        while !self.0.len().is_multiple_of(4) {
            self.0.push(0);
        }
        let words = (self.0.len() / 4) as u16;
        self.0[2..4].copy_from_slice(&words.to_le_bytes());
        self.0
    }
}

pub fn u16_at(b: &[u8], at: usize) -> u16 {
    b.get(at..at + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
}

pub fn i16_at(b: &[u8], at: usize) -> i32 {
    i32::from(u16_at(b, at) as i16)
}

pub fn u32_at(b: &[u8], at: usize) -> u32 {
    b.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

// ── The display ──────────────────────────────────────────────────────────────────────────────

/// "[host]:number[.screen]"
fn display_of(name: &str) -> Option<(String, u16)> {
    let (host, rest) = name.rsplit_once(':')?;
    let number = rest.split('.').next()?.parse().ok()?;
    Some((host.trim_start_matches("unix").trim_end_matches('/').to_string(), number))
}

/// The cookie by which the display knows this user, from the file that the login has written: entries of a family and four texts, each with its
/// length in front, highest byte first.
fn cookie_of(file: &[u8], display: u16, host: &str) -> Option<Vec<u8>> {
    let mut rest = file;
    let mut any = None;
    let display = display.to_string();
    loop {
        rest = rest.get(2..)?;
        let mut parts: [&[u8]; 4] = [&[]; 4];
        for part in &mut parts {
            let n = usize::from(u16::from_be_bytes([*rest.first()?, *rest.get(1)?]));
            *part = rest.get(2..2 + n)?;
            rest = &rest[2 + n..];
        }
        let [address, number, name, data] = parts;
        if name == b"MIT-MAGIC-COOKIE-1" && (number.is_empty() || number == display.as_bytes()) {
            if address == host.as_bytes() {
                return Some(data.to_vec());
            }
            any = Some(data.to_vec());
        }
        if rest.is_empty() {
            return any;
        }
    }
}

fn cookie(display: u16) -> Option<Vec<u8>> {
    let named = std::env::var_os("XAUTHORITY").filter(|v| !v.is_empty()).map(PathBuf::from);
    let file = named.or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".Xauthority")))?;
    let host = fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default();
    cookie_of(&fs::read(file).ok()?, display, host.trim())
}

pub trait Both: Read + Write + Send {}
impl<T: Read + Write + Send> Both for T {}

pub type Stream = Box<dyn Both>;

/// The way to the display, twice: one to speak, one to listen.
fn reach(host: &str, number: u16) -> io::Result<(Stream, Stream)> {
    if !host.is_empty() {
        let s = TcpStream::connect((host, 6000 + number))?;
        return Ok((Box::new(s.try_clone()?), Box::new(s)));
    }
    let path = format!("/tmp/.X11-unix/X{number}");
    let s = UnixStream::connect(&path);
    #[cfg(target_os = "linux")]
    let s = s.or_else(|e| {
        use std::os::linux::net::SocketAddrExt;
        let hidden = std::os::unix::net::SocketAddr::from_abstract_name(&path)?;
        UnixStream::connect_addr(&hidden).map_err(|_| e)
    });
    let s = s?;
    Ok((Box::new(s.try_clone()?), Box::new(s)))
}

/// What the display says of itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Setup {
    pub first_id: u32,
    /// Of a request, in words.
    pub longest: usize,
    pub root: u32,
    pub colormap: u32,
    pub size: (i32, i32),
    /// Depth and kind of the usual windows.
    pub usual: (u8, u32),
    /// The kind of windows with a transparent part.
    pub clear: Option<u32>,
}

/// `body`: what follows the first eight bytes of the display's welcome. Only its first screen.
fn setup_of(body: &[u8]) -> Option<Setup> {
    let vendor = usize::from(u16_at(body, 16)).next_multiple_of(4);
    let screen = body.get(32 + vendor + 8 * usize::from(*body.get(21)?)..)?;
    let mut s = Setup {
        first_id: u32_at(body, 4),
        longest: usize::from(u16_at(body, 18)),
        root: u32_at(screen, 0),
        colormap: u32_at(screen, 4),
        size: (u16_at(screen, 20).into(), u16_at(screen, 22).into()),
        usual: (*screen.get(38)?, u32_at(screen, 32)),
        clear: None,
    };
    let mut at = 40;
    let mut known = false;
    for _ in 0..*screen.get(39)? {
        let (depth, n) = (*screen.get(at)?, usize::from(u16_at(screen, at + 2)));
        at += 8;
        for _ in 0..n {
            let kind = screen.get(at..at + 24)?;
            at += 24;
            // Colours as they are, eight bits each, red highest: what is painted here.
            let plain = kind[4] == 4 && [8, 12, 16].map(|i| u32_at(kind, i)) == [0xff_0000, 0xff00, 0xff];
            known |= plain && u32_at(kind, 0) == s.usual.1;
            if plain && depth == 32 {
                s.clear.get_or_insert(u32_at(kind, 0));
            }
        }
    }
    known.then_some(s)
}

/// Knocks at the user's display: a way to speak, a way to listen, and what it says of itself.
pub fn welcome() -> Result<(Stream, Stream, Setup), String> {
    let name = std::env::var("DISPLAY").unwrap_or_default();
    let (host, number) = display_of(&name).ok_or("no display")?;
    let said = |e: io::Error| format!("the display {name}: {e}");
    let (mut to, mut from) = reach(&host, number).map_err(said)?;
    let key = cookie(number).unwrap_or_default();
    let method: &[u8] = if key.is_empty() { b"" } else { b"MIT-MAGIC-COOKIE-1" };
    // (The welcome has no length of its own at that place: it is written over with the version, 11.)
    let mut hello = Say::new(b'l', 0).u16(0).u16(method.len() as u16).u16(key.len() as u16).u16(0).b(method);
    hello.0.resize(hello.0.len().next_multiple_of(4), 0);
    let mut hello = hello.b(&key).done();
    hello[2..4].copy_from_slice(&11u16.to_le_bytes());
    to.write_all(&hello).map_err(said)?;
    let mut head = [0; 8];
    from.read_exact(&mut head).map_err(said)?;
    let mut body = vec![0; usize::from(u16_at(&head, 6)) * 4];
    from.read_exact(&mut body).map_err(said)?;
    if head[0] != 1 {
        let why = String::from_utf8_lossy(body.get(..head[1].into()).unwrap_or(&body)).trim().to_string();
        return Err(format!("the display {name} does not let Vigil in: {why}"));
    }
    let setup = setup_of(&body).ok_or("the display has colours that Vigil does not know")?;
    Ok((to, from, setup))
}

/// The next thing that the display says, whole. None: it is gone.
pub fn hear(from: &mut Stream) -> Option<Vec<u8>> {
    let mut one = vec![0; 32];
    from.read_exact(&mut one).ok()?;
    // An answer, and an event of an extension, can be longer.
    if one[0] == 1 || one[0] & 0x7f == 35 {
        let more = u32_at(&one, 4) as usize * 4;
        if more > 64 << 20 {
            return None;
        }
        one.resize(32 + more, 0);
        from.read_exact(&mut one[32..]).ok()?;
    }
    Some(one)
}

/// The keyboard as the display knows it, for a game that has not been touched yet.
pub struct Keys {
    to: Stream,
    from: Stream,
    root: u32,
    active: u32,
    process: u32,
    sent: u16,
}

impl std::fmt::Debug for Keys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Keys").finish_non_exhaustive()
    }
}

const CARDINAL: u32 = 6;
const WINDOW: u32 = 33;

impl Keys {
    pub fn open() -> Result<Keys, String> {
        let (to, from, setup) = welcome()?;
        let mut keys = Keys { to, from, root: setup.root, active: 0, process: 0, sent: 0 };
        let mut atom = |name: &str| {
            let answer = keys.ask(Say::new(16, 0).u16(name.len() as u16).u16(0).b(name.as_bytes()));
            answer.map(|a| a.map_or(0, |a| u32_at(&a, 8))).map_err(|e| format!("the display: {e}"))
        };
        let (active, process) = (atom("_NET_ACTIVE_WINDOW")?, atom("_NET_WM_PID")?);
        (keys.active, keys.process) = (active, process);
        Ok(keys)
    }

    /// The answer to a request; None: the display does not know what was asked for (a window can be gone).
    fn ask(&mut self, say: Say) -> io::Result<Option<Vec<u8>>> {
        self.sent = self.sent.wrapping_add(1);
        self.to.write_all(&say.done())?;
        loop {
            let one = hear(&mut self.from).ok_or(io::ErrorKind::ConnectionAborted)?;
            if one[0] <= 1 && u16_at(&one, 2) == self.sent {
                return Ok((one[0] == 1).then_some(one));
            }
        }
    }

    /// One number that a window has under this name; 0: none.
    fn number(&mut self, window: u32, property: u32, kind: u32) -> io::Result<u32> {
        let answer = self.ask(Say::new(20, 0).u32(window).u32(property).u32(kind).u32(0).u32(1))?;
        Ok(answer.filter(|a| u32_at(a, 16) > 0).map_or(0, |a| u32_at(&a, 32)))
    }

    /// Whether the key is held, and the window that has the keyboard is not another program's. `code`: the display's number of the key.
    pub fn is_held(&mut self, code: u8) -> io::Result<bool> {
        let held = self.ask(Say::new(44, 0))?.is_some_and(|a| a[8 + usize::from(code / 8)] >> (code % 8) & 1 != 0);
        if !held {
            return Ok(false);
        }
        let window = self.number(self.root, self.active, WINDOW)?;
        let owner = if window == 0 { 0 } else { self.number(window, self.process, CARDINAL)? };
        // (Without a desktop, or in a window that does not say whose it is, nobody knows better.)
        Ok(owner == 0 || owner == std::process::id())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displays_and_their_cookies() {
        for (name, is) in [
            (":0", Some(("", 0))),
            (":99.0", Some(("", 99))),
            ("unix:1", Some(("", 1))),
            ("localhost:10.0", Some(("localhost", 10))),
            ("", None),
            ("x", None),
            (":a", None),
        ] {
            assert_eq!(display_of(name), is.map(|(h, n)| (h.to_string(), n)), "{name}");
        }
        let entry = |host: &str, number: &str, name: &str, data: &[u8]| {
            let mut out = vec![1, 0];
            for part in [host.as_bytes(), number.as_bytes(), name.as_bytes(), data] {
                out.extend((part.len() as u16).to_be_bytes());
                out.extend(part);
            }
            out
        };
        let name = "MIT-MAGIC-COOKIE-1";
        let file = [
            entry("a", "1", name, b"one"),
            entry("b", "0", name, b"two"),
            entry("c", "", name, b"any"),
            entry("b", "2", "x", b""),
        ]
        .concat();
        assert_eq!(cookie_of(&file, 1, "b").as_deref(), Some(&b"any"[..]));
        assert_eq!(cookie_of(&file, 1, "a").as_deref(), Some(&b"one"[..]));
        assert_eq!(cookie_of(&file, 0, "b").as_deref(), Some(&b"two"[..]));
        assert_eq!((cookie_of(b"", 0, "a"), cookie_of(&file[..9], 1, "a")), (None, None));
    }

    #[test]
    fn requests_have_their_length() {
        assert_eq!(Say::new(16, 0).u16(3).u16(0).b(b"abc").done(), [16, 0, 3, 0, 3, 0, 0, 0, b'a', b'b', b'c', 0]);
        assert_eq!(Say::new(8, 0).i16(-2).done(), [8, 0, 2, 0, 0xfe, 0xff, 0, 0]);
    }

    #[test]
    fn the_welcome_is_read() {
        let mut b = vec![0u8; 32 + 4 + 8 + 40];
        b[4..8].copy_from_slice(&0x40_0000u32.to_le_bytes());
        (b[16], b[18], b[19], b[20], b[21]) = (3, 0xff, 0xff, 1, 1);
        let s = 32 + 4 + 8;
        (b[s], b[s + 4], b[s + 20], b[s + 21], b[s + 22]) = (7, 8, 0x80, 2, 0xf0);
        (b[s + 32], b[s + 38], b[s + 39]) = (0x21, 24, 2);
        for (depth, id) in [(24u8, 0x21u8), (32, 0x41)] {
            b.extend([depth, 0, 1, 0, 0, 0, 0, 0]);
            b.extend([id, 0, 0, 0, 4, 8, 0, 1, 0, 0, 0xff, 0, 0, 0xff, 0, 0, 0xff, 0, 0, 0, 0, 0, 0, 0]);
        }
        let setup = setup_of(&b).unwrap();
        assert_eq!((setup.first_id, setup.longest, setup.root, setup.colormap), (0x40_0000, 65535, 7, 8));
        assert_eq!((setup.size, setup.usual, setup.clear), ((640, 240), (24, 0x21), Some(0x41)));
        assert_eq!(setup_of(&b[..b.len() - 1]), None, "cut off");
        b[s + 32] = 0x22;
        assert_eq!(setup_of(&b), None, "colours in another order");
    }
}
