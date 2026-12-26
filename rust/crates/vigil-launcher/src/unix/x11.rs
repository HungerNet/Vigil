//! The window on Linux, in the language of X11, which every desktop understands (those with Wayland through XWayland). This program is one
//! file that needs nothing from the system: so it speaks to the display itself, without its library. What is said is described in the X Window
//! System Protocol (X11R7.7); the numbers of the requests are its.

use super::Event;
use crate::picture;
use crate::view::{H, W};
use crate::window::Place;
use std::fs;
use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::Duration;

/// How long the display may take to answer.
const ANSWER: Duration = Duration::from_secs(5);

// ── The words ────────────────────────────────────────────────────────────────────────────────

/// A request: its number, its second byte, and what follows. The length, in words of four bytes, is filled in at the end.
#[derive(Debug)]
struct Say(Vec<u8>);

impl Say {
    fn new(number: u8, second: u8) -> Say {
        Say(vec![number, second, 0, 0])
    }
    fn b(mut self, bytes: &[u8]) -> Say {
        self.0.extend_from_slice(bytes);
        self
    }
    fn u16(self, v: u16) -> Say {
        self.b(&v.to_le_bytes())
    }
    fn i16(self, v: i32) -> Say {
        self.b(&(v as i16).to_le_bytes())
    }
    fn u32(self, v: u32) -> Say {
        self.b(&v.to_le_bytes())
    }
    fn done(mut self) -> Vec<u8> {
        while self.0.len() % 4 != 0 {
            self.0.push(0);
        }
        let words = (self.0.len() / 4) as u16;
        self.0[2..4].copy_from_slice(&words.to_le_bytes());
        self.0
    }
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    b.get(at..at + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
}

fn i16_at(b: &[u8], at: usize) -> i32 {
    i32::from(u16_at(b, at) as i16)
}

fn u32_at(b: &[u8], at: usize) -> u32 {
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
    let file = named.or_else(|| Some(crate::paths::home()?.join(".Xauthority")))?;
    let host = fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default();
    cookie_of(&fs::read(file).ok()?, display, host.trim())
}

trait Both: Read + Write + Send {}
impl<T: Read + Write + Send> Both for T {}

type Stream = Box<dyn Both>;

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
struct Setup {
    first_id: u32,
    /// Of a request, in words.
    longest: usize,
    root: u32,
    colormap: u32,
    size: (i32, i32),
    /// Depth and kind of the usual windows.
    usual: (u8, u32),
    /// The kind of windows with a transparent part.
    clear: Option<u32>,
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

/// The rectangles of the screens, the first one first: from the answer of the extension RANDR.
fn monitors_of(answer: &[u8]) -> Vec<[i32; 4]> {
    let mut all = Vec::new();
    let mut at = 32;
    for _ in 0..u32_at(answer, 12) {
        let Some(m) = answer.get(at..at + 24) else { break };
        let rect = [i16_at(m, 8), i16_at(m, 10), u16_at(m, 12).into(), u16_at(m, 14).into()];
        if m[4] != 0 {
            all.insert(0, rect)
        } else {
            all.push(rect)
        }
        at += 24 + 4 * usize::from(u16_at(m, 6));
    }
    all
}

/// How much larger than usual this user has everything.
fn scale_of(resources: &str, gdk: Option<&str>) -> f32 {
    let dpi = resources.lines().find_map(|l| l.strip_prefix("Xft.dpi:")?.trim().parse::<f32>().ok());
    let scale = dpi.map(|d| d / 96.0).or_else(|| gdk?.trim().parse().ok()).unwrap_or(1.0);
    if scale.is_finite() { scale.clamp(1.0, 4.0) } else { 1.0 }
}

/// Where a window of this size goes on this screen, whose free part (without bars) is `free`.
fn spot(place: Place, screen: [i32; 4], free: Option<[i32; 4]>, (w, h): (i32, i32), gap: i32) -> (i32, i32) {
    let [x, y, sw, sh] = free.map_or(screen, |f| {
        let (l, t) = (screen[0].max(f[0]), screen[1].max(f[1]));
        let (r, b) = ((screen[0] + screen[2]).min(f[0] + f[2]), (screen[1] + screen[3]).min(f[1] + f[3]));
        if r - l > 0 && b - t > 0 { [l, t, r - l, b - t] } else { screen }
    });
    match place {
        Place::Middle => (x + (sw - w) / 2, y + (sh - h) / 2),
        Place::Corner => (x + sw - w - gap, y + sh - h - gap),
    }
}

// ── The window ───────────────────────────────────────────────────────────────────────────────

const STRING: u32 = 31;
const ATOM: u32 = 4;
const CARDINAL: u32 = 6;
const WM_NAME: u32 = 39;
const WM_NORMAL_HINTS: u32 = 40;
const WM_SIZE_HINTS: u32 = 41;
const WM_CLASS: u32 = 67;
const RESOURCE_MANAGER: u32 = 23;

pub struct Native {
    to: Stream,
    from: Receiver<Vec<u8>>,
    /// Events that came while an answer was waited for.
    kept: Vec<Vec<u8>>,
    /// Requests that were sent, as the display counts them.
    sent: u16,
    setup: Setup,
    next: u32,
    window: u32,
    paint: u32,
    hand: u32,
    is_hand: bool,
    round: bool,
    scale: f32,
    /// Where the mouse is on the whole screen, and the time of the last thing that the player did: a desktop wants to know both.
    mouse: (i32, i32),
    time: u32,
    protocols: u32,
    closes: u32,
}

impl std::fmt::Debug for Native {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Native").field("window", &self.window).finish_non_exhaustive()
    }
}

impl Native {
    pub fn open(place: Place) -> Result<Native, String> {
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
        let (tell, heard) = channel();
        std::thread::spawn(move || {
            while let Some(one) = hear(&mut from) {
                if tell.send(one).is_err() {
                    break;
                }
            }
        });
        let mut x = Native {
            to,
            from: heard,
            kept: Vec::new(),
            sent: 0,
            next: setup.first_id,
            setup,
            window: 0,
            paint: 0,
            hand: 0,
            is_hand: false,
            round: false,
            scale: 1.0,
            mouse: (0, 0),
            time: 0,
            protocols: 0,
            closes: 0,
        };
        x.make(place).map_err(said)?;
        Ok(x)
    }

    fn say(&mut self, say: Say) -> io::Result<()> {
        self.sent = self.sent.wrapping_add(1);
        self.to.write_all(&say.done())
    }

    /// The answer to a request; None: the display does not know what was asked for.
    fn ask(&mut self, say: Say) -> io::Result<Option<Vec<u8>>> {
        self.say(say)?;
        loop {
            match self.from.recv_timeout(ANSWER) {
                Ok(one) if one[0] <= 1 && u16_at(&one, 2) == self.sent => return Ok((one[0] == 1).then_some(one)),
                Ok(one) if one[0] <= 1 => {} // An error of something that was not asked for.
                Ok(event) => self.kept.push(event),
                Err(RecvTimeoutError::Timeout) => return Err(io::ErrorKind::TimedOut.into()),
                Err(RecvTimeoutError::Disconnected) => return Err(io::ErrorKind::ConnectionAborted.into()),
            }
        }
    }

    fn id(&mut self) -> u32 {
        self.next += 1;
        self.next
    }

    /// The number of a name.
    fn atom(&mut self, name: &str) -> io::Result<u32> {
        let answer = self.ask(Say::new(16, 0).u16(name.len() as u16).u16(0).b(name.as_bytes()))?;
        Ok(answer.map_or(0, |a| u32_at(&a, 8)))
    }

    /// A property of the whole screen.
    fn of_the_screen(&mut self, property: u32) -> io::Result<Vec<u8>> {
        let answer = self.ask(Say::new(20, 0).u32(self.setup.root).u32(property).u32(0).u32(0).u32(1 << 16))?;
        Ok(answer.map(|a| a[32..].to_vec()).unwrap_or_default())
    }

    fn set(&mut self, property: u32, kind: u32, bits: u8, bytes: &[u8]) -> io::Result<()> {
        let n = bytes.len() as u32 / u32::from(bits / 8);
        let say = Say::new(18, 0).u32(self.window).u32(property).u32(kind).b(&[bits, 0, 0, 0]).u32(n);
        self.say(say.b(bytes))
    }

    fn set_numbers(&mut self, name: &str, kind: u32, numbers: &[u32]) -> io::Result<()> {
        let property = self.atom(name)?;
        let bytes: Vec<u8> = numbers.iter().flat_map(|n| n.to_le_bytes()).collect();
        self.set(property, kind, 32, &bytes)
    }

    fn screens(&mut self) -> io::Result<Vec<[i32; 4]>> {
        let name = b"RANDR";
        let there = self.ask(Say::new(98, 0).u16(name.len() as u16).u16(0).b(name))?.filter(|a| a[8] != 0);
        let Some(number) = there.map(|a| a[9]) else { return Ok(Vec::new()) };
        // Which version of it is spoken comes first.
        self.ask(Say::new(number, 0).u32(1).u32(5))?;
        let root = self.setup.root;
        Ok(self.ask(Say::new(number, 42).u32(root).b(&[1, 0, 0, 0]))?.map(|a| monitors_of(&a)).unwrap_or_default())
    }

    fn make(&mut self, place: Place) -> io::Result<()> {
        let (root, resources) = (self.setup.root, self.of_the_screen(RESOURCE_MANAGER)?);
        self.scale = scale_of(&String::from_utf8_lossy(&resources), std::env::var("GDK_SCALE").ok().as_deref());
        let (w, h) = ((W as f32 * self.scale) as i32, (H as f32 * self.scale) as i32);
        let (sw, sh) = self.setup.size;
        let screen = self.screens()?.first().copied().filter(|s| s[2] > 0 && s[3] > 0).unwrap_or([0, 0, sw, sh]);
        let area = self.atom("_NET_WORKAREA")?;
        let area = self.of_the_screen(area)?;
        let free = (area.len() >= 16).then(|| [0, 4, 8, 12].map(|i| u32_at(&area, i) as i32));
        let (px, py) = spot(place, screen, free, (w, h), (16.0 * self.scale) as i32);

        // Transparent corners need somebody who puts the windows together.
        let together = self.atom("_NET_WM_CM_S0")?;
        let somebody = self.ask(Say::new(23, 0).u32(together))?.is_some_and(|a| u32_at(&a, 8) != 0);
        let (mut depth, mut kind) = self.setup.usual;
        let mut colormap = self.setup.colormap;
        if let Some(clear) = self.setup.clear.filter(|_| somebody) {
            (depth, kind, self.round) = (32, clear, true);
            colormap = self.id();
            self.say(Say::new(78, 0).u32(colormap).u32(root).u32(clear))?;
        }
        self.window = self.id();
        const EVENTS: u32 = 0x1 | 0x4 | 0x8 | 0x20 | 0x40 | 0x8000;
        let window = Say::new(1, depth).u32(self.window).u32(root).i16(px).i16(py).u16(w as u16).u16(h as u16);
        // The border's colour, the events, the colours: a window of another depth than the screen needs the first and the last.
        self.say(window.u16(0).u16(1).u32(kind).u32(0x8 | 0x800 | 0x2000).u32(0).u32(EVENTS).u32(colormap))?;
        self.paint = self.id();
        self.say(Say::new(55, 0).u32(self.paint).u32(self.window).u32(0))?;

        let utf8 = self.atom("UTF8_STRING")?;
        let title = format!("Vigil {}", crate::VERSION);
        self.set(WM_NAME, STRING, 8, title.as_bytes())?;
        let name = self.atom("_NET_WM_NAME")?;
        self.set(name, utf8, 8, title.as_bytes())?;
        self.set(WM_CLASS, STRING, 8, b"vigil\0vigil\0")?;
        self.protocols = self.atom("WM_PROTOCOLS")?;
        self.closes = self.atom("WM_DELETE_WINDOW")?;
        self.set(self.protocols, ATOM, 32, &self.closes.to_le_bytes())?;
        self.set_numbers("_NET_WM_PID", CARDINAL, &[std::process::id()])?;
        // Its place, and one size only: P(osition), (min and max) size.
        let mut hints = [0u32; 18];
        hints[0] = 0x4 | 0x8 | 0x10 | 0x20;
        (hints[1], hints[2]) = (px as u32, py as u32);
        for i in [3, 5, 7] {
            (hints[i], hints[i + 1]) = (w as u32, h as u32);
        }
        let bytes: Vec<u8> = hints.iter().flat_map(|n| n.to_le_bytes()).collect();
        self.set(WM_NORMAL_HINTS, WM_SIZE_HINTS, 32, &bytes)?;
        // Without the desktop's own frame.
        let motif = self.atom("_MOTIF_WM_HINTS")?;
        self.set_numbers("_MOTIF_WM_HINTS", motif, &[2, 0, 0, 0, 0])?;
        let mut icon = Vec::new();
        for size in [32usize, 128] {
            icon.extend([size as u32, size as u32]);
            let pixels = picture::icon(size);
            icon.extend(pixels.chunks_exact(4).map(|p| u32::from_be_bytes([p[3], p[0], p[1], p[2]])));
        }
        self.set_numbers("_NET_WM_ICON", CARDINAL, &icon)?;

        let (font, hand) = (self.id(), self.id());
        self.say(Say::new(45, 0).u32(font).u16(6).u16(0).b(b"cursor"))?;
        let white = 0xffff;
        self.say(
            Say::new(94, 0)
                .u32(hand)
                .u32(font)
                .u32(font)
                .u16(60)
                .u16(61)
                .u16(0)
                .u16(0)
                .u16(0)
                .u16(white)
                .u16(white)
                .u16(white),
        )?;
        self.hand = hand;
        Ok(())
    }

    /// A message to the desktop about the window.
    fn tell_the_desktop(&mut self, what: &str, data: [u32; 5]) -> io::Result<()> {
        let (root, what) = (self.setup.root, self.atom(what)?);
        let mut say = Say::new(25, 0).u32(root).u32(0x18_0000).b(&[33, 32, 0, 0]).u32(self.window).u32(what);
        for d in data {
            say = say.u32(d);
        }
        self.say(say)
    }

    fn set_above(&mut self, now: bool) -> io::Result<()> {
        let above = self.atom("_NET_WM_STATE_ABOVE")?;
        self.tell_the_desktop("_NET_WM_STATE", [now.into(), above, 0, 1, 0])
    }

    pub fn scale(&self) -> f32 {
        self.scale
    }

    pub fn edge(&self) -> picture::Edge {
        if self.round { picture::Edge::Round } else { picture::Edge::Square }
    }

    pub fn show(&mut self, quietly: bool) {
        let _ = self.shows(quietly);
    }

    fn shows(&mut self, quietly: bool) -> io::Result<()> {
        if quietly {
            // Above the others from its beginning, and "the player did nothing that opened it": it gets no keyboard.
            let above = self.atom("_NET_WM_STATE_ABOVE")?;
            self.set_numbers("_NET_WM_STATE", ATOM, &[above])?;
            self.set_numbers("_NET_WM_USER_TIME", CARDINAL, &[0])?;
        }
        self.say(Say::new(8, 0).u32(self.window))
    }

    pub fn to_front(&mut self) {
        // (2: a program that the player uses to move windows, which may do this at any time.)
        let _ = self.tell_the_desktop("_NET_ACTIVE_WINDOW", [2, self.time, 0, 0, 0]);
    }

    pub fn raise(&mut self, stays: bool) {
        let _ = self.set_above(true);
        if !stays {
            let _ = self.set_above(false);
        }
    }

    pub fn set_hand(&mut self, on: bool) {
        if std::mem::replace(&mut self.is_hand, on) != on {
            let cursor = if on { self.hand } else { 0 };
            let _ = self.say(Say::new(2, 0).u32(self.window).u32(0x4000).u32(cursor));
        }
    }

    /// The desktop moves the window with the mouse, from here on.
    pub fn drag(&mut self) {
        let (x, y) = self.mouse;
        let _ = self.say(Say::new(27, 0).u32(self.time));
        let _ = self.tell_the_desktop("_NET_WM_MOVERESIZE", [x as u32, y as u32, 8, 1, 1]);
    }

    pub fn put(&mut self, pixels: &[u8], (w, _): (usize, usize)) {
        let depth = if self.round { 32 } else { self.setup.usual.0 };
        let rows = ((self.setup.longest * 4).saturating_sub(24) / (w * 4)).max(1);
        for (i, part) in pixels.chunks(rows * w * 4).enumerate() {
            let height = (part.len() / (w * 4)) as u16;
            let say = Say::new(72, 2).u32(self.window).u32(self.paint).u16(w as u16).u16(height);
            let mut say = say.i16(0).i16((i * rows) as i32).b(&[0, depth, 0, 0]);
            say.0.extend(part.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], p[3]]));
            let _ = self.say(say);
        }
    }

    pub fn events(&mut self) -> Vec<Event> {
        let mut all = std::mem::take(&mut self.kept);
        let gone = loop {
            match self.from.try_recv() {
                Ok(one) => all.push(one),
                Err(e) => break e == std::sync::mpsc::TryRecvError::Disconnected,
            }
        };
        let mut out: Vec<Event> = all.iter().filter_map(|e| self.event(e)).collect();
        if gone {
            out.push(Event::Close); // The desktop has ended.
        }
        out
    }

    fn event(&mut self, e: &[u8]) -> Option<Event> {
        // (The highest bit: another program has sent it.)
        let kind = e[0] & 0x7f;
        if (2..=8).contains(&kind) {
            self.time = u32_at(e, 4);
            self.mouse = (i16_at(e, 20), i16_at(e, 22));
        }
        match (kind, e[1]) {
            (2, 9) => Some(Event::Escape),
            (2, 36 | 104) => Some(Event::Enter),
            (4, 1) => Some(Event::Down),
            (5, 1) => Some(Event::Up),
            (6, _) => Some(Event::Move(i16_at(e, 24) as f32, i16_at(e, 26) as f32)),
            (8, _) => Some(Event::Leave),
            (12, _) => Some(Event::Bare),
            (33, 32) if u32_at(e, 8) == self.protocols && u32_at(e, 12) == self.closes => Some(Event::Close),
            _ => None,
        }
    }
}

impl Drop for Native {
    fn drop(&mut self) {
        let _ = self.say(Say::new(4, 0).u32(self.window));
    }
}

/// The next thing that the display says, whole. None: it is gone.
fn hear(from: &mut Stream) -> Option<Vec<u8>> {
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

    #[test]
    fn where_the_window_goes() {
        let screen = [1920, 0, 1920, 1080];
        assert_eq!(spot(Place::Middle, screen, None, (480, 340), 16), (2640, 370));
        assert_eq!(spot(Place::Corner, screen, Some([0, 30, 3840, 1000]), (480, 340), 16), (3344, 674));
        assert_eq!(
            spot(Place::Corner, screen, Some([0, 0, 100, 100]), (480, 340), 16),
            (3344, 724),
            "of another screen"
        );
        let mut answer = vec![0u8; 32];
        answer[12] = 2;
        for (first, x) in [(0u8, 0u8), (1, 200)] {
            answer.extend([0, 0, 0, 0, first, 0, 1, 0, x, 0, 0, 0, 100, 0, 50, 0, 0, 0, 0, 0, 0, 0, 0, 0, 9, 9, 9, 9]);
        }
        assert_eq!(monitors_of(&answer), [[200, 0, 100, 50], [0, 0, 100, 50]]);
        assert_eq!(monitors_of(&answer[..50]), Vec::<[i32; 4]>::new());
    }

    #[test]
    fn how_large_everything_is() {
        assert_eq!(scale_of("Xcursor.size:\t24\nXft.dpi:\t144\n", None), 1.5);
        assert_eq!((scale_of("", Some("2")), scale_of("Xft.dpi: 48", Some("2")), scale_of("", None)), (2.0, 1.0, 1.0));
        assert_eq!((scale_of("Xft.dpi: NaN", None), scale_of("Xft.dpi: 99999", None)), (1.0, 4.0));
    }
}
