//! The window on Linux, in the language of X11, which every desktop understands (those with Wayland through XWayland). This program is one
//! file that needs nothing from the system: so it speaks to the display itself, without its library (vigil-handshake's x11.rs has the words).

use super::Event;
use crate::picture;
use crate::view::{H, W};
use crate::window::Place;
use std::io;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::Duration;
use vigil_handshake::x11::{Say, Setup, Stream, hear, i16_at, u16_at, u32_at, welcome};

/// How long the display may take to answer.
const ANSWER: Duration = Duration::from_secs(5);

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
        let (to, mut from, setup) = welcome()?;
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
        x.make(place).map_err(|e| format!("the display: {e}"))?;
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

#[cfg(test)]
mod tests {
    use super::*;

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
