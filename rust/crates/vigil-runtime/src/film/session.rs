//! One viewer: joins, flies about in the film, and has its controls in the hand. What is said to the game for that, its version decides
//! ([`Voice`]).

mod noise;

use super::voice::{self, Comes, Control, Flight, Heard, Link, Listed, VIEWER, Voice, WINDOW, ended};
use super::wire::{self, Packet, Read};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};
use vigil_formats::film::{self, Actor, Board, Change, Film, Look, Place, Row, Sign, ThingSeen, World};

/// The actors' numbers in the game begin here.
const FIRST: i32 = 1000;
/// And those of everything else here.
const THINGS: i32 = 100_000;
/// Farther from the viewer things are not shown (blocks).
const THINGS_NEAR: f64 = 96.0;
/// How far from the viewer the world is there (columns), and how far it goes again.
const NEAR: i32 = 10;
const FAR: i32 = 13;
const COLUMNS_A_STEP: usize = 8;
/// No world has more sections on each other.
const HIGH: u8 = 64;
const STEP: Duration = Duration::from_millis(50);
const SPEEDS: [f64; 6] = [0.1, 0.25, 0.5, 1.0, 2.0, 4.0];
const JUMP: f64 = 10.0 * 20.0;
/// Before a piece of evidence, so that one sees how it came to it (ticks).
const LEAD: f64 = 5.0 * 20.0;
/// The game says a held button again every 200 ms: that is one press.
const ONE_PRESS: Duration = Duration::from_millis(230);

/// For so many steps a thing flies on by itself before the game is told again where it is: a second.
const STEPS_ALONE: u32 = 20;

const PLAYERS: i16 = 0;
const SLOWER: i16 = 2;
const BACK: i16 = 3;
const PAUSE: i16 = 4;
const ON: i16 = 5;
const FASTER: i16 = 6;
const EARLIER: i16 = 7;
const LATER: i16 = 8;
const HEADS: usize = 54;
/// With more changes at once nothing breaks: a part of the world has come.
const MOST_BREAK: usize = 32;

pub fn serve(stream: TcpStream, film: &Film, voice: &dyn Voice, stop: &AtomicBool) -> io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_nodelay(true)?;
    // Whoever does not read any more does not hold this up.
    stream.set_write_timeout(Some(Duration::from_secs(20)))?;
    let (told, packets) = channel();
    let from = stream.try_clone()?;
    from.set_read_timeout(Some(Duration::from_millis(200)))?;
    let done = Arc::new(AtomicBool::new(false));
    let is_done = Arc::clone(&done);
    let reader = std::thread::Builder::new()
        .name("vigil-film-reader".into())
        .spawn(move || voice::listen(from, &told, &is_done))?;
    let mut s = Session::new(stream, film, voice);
    let result = s.join(&packets, stop).and_then(|joined| if joined { s.run(&packets, stop) } else { Ok(()) });
    let _ = s.stream.shutdown(Shutdown::Both);
    done.store(true, Ordering::Relaxed);
    let _ = reader.join();
    result
}

/// A thing as the game was told of it last, and for how many steps it was not told where that is.
#[derive(Clone, Copy, Debug)]
struct Shown {
    place: Place,
    flight: Flight,
    steps: u32,
}

/// Somebody in the list of players as the game was told of them last: which entry of the film's lists, their place, and whether they are invisible.
type InList = (Arc<Row>, usize, bool);

struct Session<'f> {
    stream: TcpStream,
    film: &'f Film,
    voice: &'f dyn Voice,
    /// The moment that is shown, in ticks.
    now: f64,
    playing: bool,
    speed: usize,
    world: World,
    columns: BTreeSet<(i32, i32)>,
    sent: BTreeSet<(i32, i32)>,
    /// The column that the game was told to have the world around.
    middle: Option<(i32, i32)>,
    /// What each actor is shown as; `None`: not at all.
    shown: Vec<Option<(Place, Look)>>,
    /// Which things are shown, where, and how they go on.
    things: BTreeMap<usize, Shown>,
    /// Whose eyes the viewer sees through.
    through: Option<usize>,
    at: [f64; 3],
    hand: i16,
    pressed: Instant,
    /// Whom each head in the window means.
    heads: Vec<usize>,
    said: String,
    /// How many of the film's boards and lists have been: the last of them is shown.
    boards: usize,
    tabs: usize,
    /// Everybody whom the game has in its list; `None`: it was told not to show them there.
    list: BTreeMap<[u8; 16], Option<InList>>,
    /// Somebody came, went, or is seen in another way since the list was told.
    list_is_old: bool,
    /// Those who are only in the list, by the numbers that they had in the match.
    only_listed: BTreeMap<Vec<u8>, u32>,
    steps: Vec<noise::Steps>,
}

impl<'f> Session<'f> {
    fn new(stream: TcpStream, film: &'f Film, voice: &'f dyn Voice) -> Session<'f> {
        Session {
            stream,
            film,
            voice,
            now: 0.0,
            playing: true,
            speed: 3,
            world: film.world_at(0),
            columns: film.world.keys().map(|(x, z, _)| (*x, *z)).collect(),
            sent: BTreeSet::new(),
            middle: None,
            shown: vec![None; film.actors.len()],
            things: BTreeMap::new(),
            through: None,
            at: [0.0, 100.0, 0.0],
            hand: PAUSE,
            pressed: Instant::now(),
            heads: Vec::new(),
            said: String::new(),
            boards: 0,
            tabs: 0,
            list: BTreeMap::new(),
            list_is_old: true,
            only_listed: BTreeMap::new(),
            steps: vec![noise::Steps::default(); film.actors.len()],
        }
    }

    fn send(&mut self, p: Packet) -> io::Result<()> {
        self.stream.write_all(&p.framed())
    }

    fn send_all(&mut self, all: Vec<Packet>) -> io::Result<()> {
        all.into_iter().try_for_each(|p| self.send(p))
    }

    // ── Coming in ──────────────────────────────────────────────────────────────────────────────

    /// No: they only asked for the list of servers, or have another version.
    fn join(&mut self, packets: &Receiver<Vec<u8>>, stop: &AtomicBool) -> io::Result<bool> {
        let (title, voice) = (self.title(), self.voice);
        let mut link = Link { stream: &mut self.stream, packets, stop };
        let hello = link.next()?;
        let mut r = Read(&hello);
        let (kind, version) = (r.var().ok_or_else(ended)?, r.var().ok_or_else(ended)?);
        let wants = r.text().and_then(|_| r.short()).and_then(|_| r.var());
        match (kind, wants) {
            (0, Some(1)) => {
                link.next()?;
                let about = format!(
                    r#"{{"version":{{"name":"{}","protocol":{}}},"players":{{"max":1,"online":0}},"description":{}}}"#,
                    voice.version(),
                    voice.protocol(),
                    String::from_utf8_lossy(&wire::chat(&title))
                );
                link.send(Packet::new(0).text(about.as_bytes()))?;
                let ping = link.next()?;
                link.send(Packet::new(1).bytes(ping.get(1..).unwrap_or_default()))?;
                return Ok(false);
            }
            (0, Some(2)) => {}
            _ => return Err(ended()),
        }
        if version != voice.protocol() {
            let version = voice.version();
            let line = format!("This match was recorded in {version}. Watch it in {version}.");
            link.send(Packet::new(0).says(line.as_bytes()))?;
            return Ok(false);
        }
        let login = link.next()?;
        let name = Read(login.get(1..).unwrap_or_default()).text().filter(|n| n.len() <= 16).ok_or_else(ended)?;
        voice.enter(&mut link, name, uuid_of(0))?;
        self.begin(name, packets, stop)?;
        Ok(true)
    }

    fn title(&self) -> Vec<u8> {
        let head = &self.film.head;
        let parts: Vec<&[u8]> = [&head.mode[..], &head.server[..]].into_iter().filter(|p| !p.is_empty()).collect();
        if parts.is_empty() { b"Vigil replay".to_vec() } else { parts.join(" \u{b7} ".as_bytes()) }
    }

    fn begin(&mut self, name: &[u8], packets: &Receiver<Vec<u8>>, stop: &AtomicBool) -> io::Result<()> {
        self.send_all(self.voice.begin(name, uuid_of(0)))?;
        if !self.film.tabs.is_empty() {
            self.send_all(self.voice.list_begins(uuid_of(0)))?;
        }
        self.send_all(self.voice.fly())?;
        let first = self.film.actors.iter().find(|a| a.who.local).or(self.film.actors.first());
        let start = first.map_or_else(|| self.middle(), |a| behind(a.place(f64::from(a.from))));
        self.go(start)?;
        if self.voice.answers_first() {
            Link { stream: &mut self.stream, packets, stop }.next()?;
        }
        for _ in 0..4 {
            self.bring_columns()?;
        }
        self.go(start)?;
        self.send_all(self.voice.title(&self.title(), b"Right-click the items in your hand"))?;
        self.send(self.voice.hand(PAUSE))?;
        self.items()
    }

    /// Where the world is, if there is nobody to look at.
    fn middle(&self) -> Place {
        let (x, z) = self.columns.iter().nth(self.columns.len() / 2).copied().unwrap_or_default();
        Place::new([f64::from(x * 16 + 8), 100.0, f64::from(z * 16 + 8)], 0.0, 45.0)
    }

    fn go(&mut self, to: Place) -> io::Result<()> {
        self.at = to.pos();
        self.send(self.voice.go(to))
    }

    // ── The time ───────────────────────────────────────────────────────────────────────────────

    fn run(&mut self, packets: &Receiver<Vec<u8>>, stop: &AtomicBool) -> io::Result<()> {
        let mut due = Instant::now();
        let mut steps = 0i32;
        while !stop.load(Ordering::Relaxed) {
            loop {
                match packets.try_recv() {
                    Ok(p) => self.hears(&p)?,
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return Ok(()),
                }
            }
            if self.playing {
                self.play()?;
            } else {
                // (What flies would fall while the time stands still.)
                self.hold_things()?;
            }
            self.bring_columns()?;
            self.tell_time(steps % 40 == 0)?;
            if steps % 100 == 0 {
                self.send(self.voice.alive(steps + 1))?;
            }
            steps = steps.wrapping_add(1) & 0x3FFF_FFFF;
            due += STEP;
            match due.checked_duration_since(Instant::now()) {
                Some(rest) => std::thread::sleep(rest),
                // The computer was busy, or slept: that time is not made up for.
                None => due = Instant::now(),
            }
        }
        self.send(self.voice.ends(b"Vigil closed this replay."))
    }

    fn end(&self) -> f64 {
        f64::from(self.film.ticks)
    }

    /// One step on.
    fn play(&mut self) -> io::Result<()> {
        let was = self.now as u32;
        self.now = (self.now + SPEEDS[self.speed]).min(self.end());
        let now = self.now as u32;
        self.break_blocks(was, now)?;
        self.place_blocks(was, now)?;
        self.change_blocks(was, now)?;
        self.show(Some(was))?;
        self.show_things()?;
        self.show_board()?;
        self.show_list()?;
        self.make_noise(was, now)?;
        let film = self.film;
        let new = |t: u32| (was + 1..=now).contains(&t);
        for sign in film.signs.iter().filter(|s| new(s.tick)) {
            self.write_sign(sign)?;
        }
        for (_, line) in film.said.iter().filter(|s| new(s.0)) {
            self.say(&[b"\xC2\xA78", &line[..]].concat())?;
        }
        for m in film.marks.iter().filter(|m| new(m.tick)) {
            let name = &film.actors[m.actor].who.name;
            let line = [b"\xC2\xA7e", &clock(m.tick)[..], b" \xC2\xA7c", name, b" \xC2\xA77", &m.what].concat();
            self.say(&line)?;
        }
        if self.now >= self.end() {
            self.playing = false;
            self.items()?;
        }
        Ok(())
    }

    /// How it looks and sounds when blocks go, a few at a time.
    fn break_blocks(&mut self, was: u32, now: u32) -> io::Result<()> {
        let changes = self.film.changes_between(was, now);
        if changes.len() > MOST_BREAK {
            return Ok(());
        }
        let broken = |c: &Change| {
            let before = self.world.get(&c.spot).map_or(0, |s| s[usize::from(c.at)]);
            let seen = c.block == 0 && before != 0 && self.sent.contains(&(c.spot.0, c.spot.1));
            seen.then(|| self.voice.breaks(self.place_of(c), before))
        };
        let broken: Vec<_> = changes.iter().filter_map(broken).collect();
        self.send_all(broken)?;
        Ok(())
    }

    fn place_of(&self, c: &Change) -> [i32; 3] {
        let ((x, z, y), at) = (c.spot, i32::from(c.at));
        let y = i32::from(y) + self.film.head.low;
        [x * 16 + (at & 15), y * 16 + (at >> 8), z * 16 + (at >> 4 & 15)]
    }

    fn change_blocks(&mut self, was: u32, now: u32) -> io::Result<()> {
        let film = self.film;
        let changes = film.changes_between(was, now);
        film::apply(&mut self.world, changes);
        let mut again = BTreeSet::new();
        for c in changes {
            let (x, z, _) = c.spot;
            if self.columns.insert((x, z)) || !self.sent.contains(&(x, z)) {
                continue;
            }
            if changes.len() > 256 {
                again.insert((x, z));
                continue;
            }
            self.send(self.voice.block(self.place_of(c), c.block))?;
        }
        for (x, z) in again {
            self.send_column(x, z)?;
        }
        Ok(())
    }

    /// To another moment.
    fn jump(&mut self, to: f64) -> io::Result<()> {
        let was = self.now as u32;
        self.now = to.clamp(0.0, self.end());
        let now = self.now as u32;
        if now >= was {
            self.change_blocks(was, now)?;
        } else {
            let before = std::mem::replace(&mut self.world, self.film.world_at(now));
            let other = |(x, z): &(i32, i32)| {
                (0..HIGH).any(|y| match (self.world.get(&(*x, *z, y)), before.get(&(*x, *z, y))) {
                    (Some(a), Some(b)) => !Arc::ptr_eq(a, b) && a != b,
                    (a, b) => a.is_some() != b.is_some(),
                })
            };
            let others: Vec<_> = self.sent.iter().copied().filter(other).collect();
            for (x, z) in others {
                self.send_column(x, z)?;
            }
        }
        // Everybody comes anew: nobody runs through the world to where they are then.
        for i in 0..self.shown.len() {
            self.hide(i)?;
        }
        self.show(None)?;
        self.forget_things()?;
        self.show_things()?;
        self.show_board()?;
        self.show_list()?;
        self.steps.fill(noise::Steps::default());
        if let Some(i) = self.through {
            if self.shown[i].is_some() {
                self.send_all(self.voice.see_through(FIRST + i as i32))?;
            } else {
                self.leave_the_eyes()?;
            }
        }
        self.tell_time(true)
    }

    // ── The world ──────────────────────────────────────────────────────────────────────────────

    fn send_column(&mut self, x: i32, z: i32) -> io::Result<()> {
        let there: Vec<_> =
            self.world.range((x, z, 0)..=(x, z, HIGH)).map(|((_, _, y), section)| (*y, &**section)).collect();
        let all = self.voice.column(x, z, &there);
        self.sent.insert((x, z));
        self.send_all(all)?;
        let (film, now) = (self.film, self.now as u32);
        let mut here: BTreeMap<[i32; 3], &Sign> = BTreeMap::new();
        for sign in film.signs.iter().filter(|s| s.tick <= now && (s.at[0] >> 4, s.at[2] >> 4) == (x, z)) {
            here.insert(sign.at, sign);
        }
        here.into_values().try_for_each(|sign| self.write_sign(sign))
    }

    fn write_sign(&mut self, sign: &Sign) -> io::Result<()> {
        let [x, y, z] = sign.at;
        let column = (x >> 4, z >> 4);
        // (The game complains in the chat where there is no sign.)
        let part = u8::try_from((y >> 4) - self.film.head.low).ok();
        let block = part.and_then(|part| self.world.get(&(column.0, column.1, part))).map(|part| {
            let at = (y & 15) << 8 | (z & 15) << 4 | x & 15;
            part[at as usize]
        });
        match block {
            Some(state) if self.sent.contains(&column) && self.voice.is_sign(state) => {
                self.send(self.voice.sign(sign, state))
            }
            _ => Ok(()),
        }
    }

    // ── Things and mobs ────────────────────────────────────────────────────────────────────────

    fn show_things(&mut self) -> io::Result<()> {
        let (film, now, at) = (self.film, self.now as u32, self.at);
        let near = |p: &Place| p.pos().iter().zip(at).all(|(a, b)| (a - b).abs() < THINGS_NEAR);
        for (i, t) in film.things.iter().enumerate() {
            // (They are in the order in which they came.)
            if t.from > now {
                break;
            }
            let place = if t.here(now) { t.place_at(self.now) } else { Place::default() };
            if !t.here(now) || !near(&place) {
                if self.things.remove(&i).is_some() {
                    self.send_all(self.voice.goes(THINGS + i as i32, None))?;
                }
                continue;
            }
            let flight = self.flight_of(t);
            let steps = self.things.get(&i).map_or(0, |s| s.steps + 1);
            match self.things.insert(i, Shown { place, flight, steps }) {
                None => {
                    if !self.spawn_thing(i, t, place, flight)? {
                        self.things.remove(&i);
                    }
                }
                // The game draws a new place at once, in the middle of its own way there: what flies on is told its speed only.
                Some(was)
                    if was.steps < STEPS_ALONE
                        && self.voice.flies(&t.thing)
                        && flight.step != [0.0; 3]
                        && was.flight.leads(was.place, place) =>
                {
                    // (Each time: the game slows it by itself.)
                    self.send(self.voice.thing_goes_on(THINGS + i as i32, &t.thing, flight.step))?;
                }
                Some(was) if (was.place, was.flight) != (place, flight) => {
                    self.things.insert(i, Shown { place, flight, steps: 0 });
                    self.move_thing(i, place, flight)?;
                }
                Some(_) => {}
            }
        }
        Ok(())
    }

    fn forget_things(&mut self) -> io::Result<()> {
        for i in std::mem::take(&mut self.things).into_keys() {
            self.send_all(self.voice.goes(THINGS + i as i32, None))?;
        }
        Ok(())
    }

    fn hold_things(&mut self) -> io::Result<()> {
        let flying: Vec<_> = self
            .things
            .iter()
            .map(|(i, p)| (*i, *p))
            .filter(|(i, s)| s.flight.step != [0.0; 3] || self.voice.flies(&self.film.things[*i].thing))
            .collect();
        flying.into_iter().try_for_each(|(i, Shown { place, flight, .. })| {
            let flight = Flight { step: [0.0; 3], ..flight };
            self.things.insert(i, Shown { place, flight, steps: 0 });
            self.move_thing(i, place, flight)
        })
    }

    fn flight_of(&self, t: &ThingSeen) -> Flight {
        let here = t.place_at(self.now).pos();
        let far = |a: [f64; 3], b: [f64; 3]| [0, 1, 2].map(|k| b[k] - a[k]);
        let last = f64::from(t.to.saturating_sub(1));
        let until = |ticks: f64| far(here, t.place_at((self.now + ticks).min(last)).pos());
        let mut way = until(1.0);
        if way == [0.0; 3] {
            // (It ends here, or lies: as it came.)
            way = far(t.place_at((self.now - 1.0).max(f64::from(t.from))).pos(), here);
        }
        Flight { way, step: if self.playing { until(SPEEDS[self.speed]) } else { [0.0; 3] } }
    }

    fn move_thing(&mut self, i: usize, place: Place, flight: Flight) -> io::Result<()> {
        self.send_all(self.voice.thing_moves(THINGS + i as i32, &self.film.things[i].thing, place, flight))
    }

    /// No: the game cannot be shown one of these.
    fn spawn_thing(&mut self, i: usize, t: &ThingSeen, place: Place, flight: Flight) -> io::Result<bool> {
        match self.voice.thing(THINGS + i as i32, &t.thing, place, flight) {
            Some(all) => self.send_all(all).map(|()| true),
            None => Ok(false),
        }
    }

    /// Those near the viewer that are missing, the nearest first; and the far ones go.
    fn bring_columns(&mut self) -> io::Result<()> {
        let (cx, cz) = ((self.at[0] / 16.0).floor() as i32, (self.at[2] / 16.0).floor() as i32);
        let off = |(x, z): (i32, i32)| (i64::from(x) - i64::from(cx)).abs().max((i64::from(z) - i64::from(cz)).abs());
        let gone: Vec<_> = self.sent.iter().copied().filter(|c| off(*c) > i64::from(FAR)).collect();
        for c in gone {
            self.sent.remove(&c);
            self.send(self.voice.forget(c.0, c.1))?;
        }
        // (Only now: it does not listen to what is said of columns that are far from there.)
        if self.middle != Some((cx, cz)) {
            self.middle = Some((cx, cz));
            if let Some(p) = self.voice.around(cx, cz) {
                self.send(p)?;
            }
        }
        let mut missing: Vec<_> = (cx.saturating_sub(NEAR)..=cx.saturating_add(NEAR))
            .flat_map(|x| (cz.saturating_sub(NEAR)..=cz.saturating_add(NEAR)).map(move |z| (x, z)))
            .filter(|c| self.columns.contains(c) && !self.sent.contains(c))
            .collect();
        missing.sort_by_key(|c| off(*c));
        for (x, z) in missing.into_iter().take(COLUMNS_A_STEP) {
            self.send_column(x, z)?;
        }
        Ok(())
    }

    // ── The players ────────────────────────────────────────────────────────────────────────────

    fn hide(&mut self, i: usize) -> io::Result<()> {
        if self.shown[i].take().is_some() {
            self.send_all(self.voice.goes(FIRST + i as i32, Some(uuid_of(i + 1))))?;
            self.list.remove(&uuid_of(i + 1));
            self.list_is_old = true;
        }
        Ok(())
    }

    // ── Beside them ────────────────────────────────────────────────────────────────────────────

    fn show_board(&mut self) -> io::Result<()> {
        let all = &self.film.boards;
        let n = all.partition_point(|b| b.0 <= self.now as u32);
        let before = std::mem::replace(&mut self.boards, n);
        let nothing = Board::default();
        let of = |n: usize| n.checked_sub(1).map_or(&nothing, |i| &all[i].1);
        if of(before) == of(n) {
            return Ok(());
        }
        self.send_all(self.voice.board(of(before), of(n)))
    }

    /// Who is in the list of players. Those of the match who are there are in it with their own head; for the others it gets an entry.
    fn show_list(&mut self) -> io::Result<()> {
        let film = self.film;
        let n = film.tabs.partition_point(|t| t.0 <= self.now as u32);
        let before = std::mem::replace(&mut self.tabs, n);
        if before == n && !self.list_is_old || film.tabs.is_empty() {
            return Ok(());
        }
        self.list_is_old = false;
        let around = |n: usize| {
            n.checked_sub(1).map_or((&b""[..], &b""[..]), |i| (&film.tabs[i].1.header[..], &film.tabs[i].1.footer[..]))
        };
        if around(before) != around(n) {
            self.send(self.voice.around_the_list(around(n).0, around(n).1))?;
        }
        let here: BTreeMap<&[u8], (usize, bool)> = (0..self.shown.len())
            .filter_map(|i| Some((i, self.shown[i]?.1.flags & film::INVISIBLE != 0)))
            .map(|(i, hidden)| (&film.actors[i].who.uuid[..], (i, hidden)))
            .collect();
        let mut now: BTreeMap<[u8; 16], Option<InList>> = BTreeMap::new();
        for (rank, row) in n.checked_sub(1).map_or(&[][..], |i| &film.tabs[i].1.rows).iter().enumerate() {
            let (uuid, hidden) = match here.get(&row.uuid[..]) {
                Some((i, hidden)) => (uuid_of(i + 1), *hidden),
                None => {
                    let next = self.only_listed.len() as u32;
                    let mut id = uuid_of(*self.only_listed.entry(row.uuid.clone()).or_insert(next) as usize);
                    id[5] = b'L';
                    (id, false)
                }
            };
            now.insert(uuid, Some((Arc::clone(row), rank, hidden)));
        }
        for (i, _) in here.values() {
            now.entry(uuid_of(i + 1)).or_insert(None);
        }
        let own = |uuid: &[u8; 16]| uuid[5] == b'F';
        let gone: Vec<_> = self.list.keys().filter(|id| !now.contains_key(*id) && !own(id)).copied().collect();
        for uuid in gone {
            self.send(self.voice.leaves_the_list(uuid))?;
        }
        for (uuid, entry) in &now {
            let was = self.list.get(uuid);
            if was == Some(entry) {
                continue;
            }
            let new = was.is_none() && !own(uuid);
            match entry {
                Some((row, rank, hidden)) => {
                    let (name, shown) = (short_name(&row.name), &row.shown[..]);
                    let somebody = Listed { uuid: *uuid, name, shown, ping: row.ping, rank: *rank, hidden: *hidden };
                    self.send_all(self.voice.lists(&somebody, new))?;
                }
                None => {
                    if let Some(p) = self.voice.unlists(*uuid) {
                        self.send(p)?;
                    }
                }
            }
        }
        self.list = now;
        Ok(())
    }

    /// Everybody as they are now. `since`: what they did after that tick is done too.
    fn show(&mut self, since: Option<u32>) -> io::Result<()> {
        let film = self.film;
        let tick = self.now as u32;
        for (i, a) in film.actors.iter().enumerate() {
            if !a.here(tick) {
                if self.through == Some(i) && self.shown[i].is_some() {
                    self.leave_the_eyes()?;
                }
                self.hide(i)?;
                continue;
            }
            let id = FIRST + i as i32;
            let (place, look) = (a.place(self.now), a.look(tick));
            let was = self.shown[i].replace((place, look));
            match was {
                None => self.spawn(i, a, place, look)?,
                Some((before, _)) if before != place => self.send_all(self.voice.moves(id, place))?,
                Some(_) => {}
            }
            let looked = was.map(|w| w.1);
            if looked.is_none_or(|l| (l.flags ^ look.flags) & film::INVISIBLE != 0) {
                self.list_is_old = true;
            }
            if looked.is_some_and(|l| l.flags != look.flags) {
                self.send(self.voice.looks(id, look.flags))?;
            }
            for (slot, item) in look.items.iter().enumerate() {
                if looked.map_or(item.id > 0, |l| l.items[slot] != *item)
                    && let Some(p) = self.voice.holds(id, slot, item)
                {
                    self.send(p)?;
                }
            }
            for (_, act) in since.map_or(&[][..], |since| a.acts_between(since, tick)) {
                self.send_all(self.voice.acts(id, *act, place))?;
            }
            if self.through == Some(i) {
                self.at = place.pos();
            }
        }
        Ok(())
    }

    fn spawn(&mut self, i: usize, a: &Actor, place: Place, look: Look) -> io::Result<()> {
        let (id, uuid) = (FIRST + i as i32, uuid_of(i + 1));
        let name = short_name(&a.who.name);
        self.send_all(self.voice.comes(&Comes { id, uuid, name, who: &a.who, place, look }))
    }

    fn see_through(&mut self, i: usize) -> io::Result<()> {
        if self.shown.get(i).is_none_or(Option::is_none) {
            return Ok(());
        }
        self.through = Some(i);
        self.send_all(self.voice.see_through(FIRST + i as i32))?;
        let line = [b"\xC2\xA7f", &self.film.actors[i].who.name[..], b" \xC2\xA77\xC2\xB7 Sneak to leave"].concat();
        self.say(&line)
    }

    fn leave_the_eyes(&mut self) -> io::Result<()> {
        let Some(i) = self.through.take() else { return Ok(()) };
        self.send_all(self.voice.see_through(VIEWER))?;
        self.send_all(self.voice.fly())?;
        self.go(behind(self.film.actors[i].place(self.now)))?;
        self.items()
    }

    // ── The controls ───────────────────────────────────────────────────────────────────────────

    fn hears(&mut self, packet: &[u8]) -> io::Result<()> {
        match self.voice.hears(packet) {
            Some(Heard::Line(line)) => self.command(&String::from_utf8_lossy(&line))?,
            Some(Heard::On(id)) if self.through.is_none() => {
                if let Some(i) = usize::try_from(id - FIRST).ok().filter(|i| *i < self.shown.len()) {
                    self.pressed = Instant::now(); // (the item in the hand is not meant)
                    self.see_through(i)?;
                }
            }
            Some(Heard::At(at)) if self.through.is_none() => self.at = at.map(|v| v.clamp(-3e7, 3e7)),
            // It comes back.
            Some(Heard::Threw) => self.items()?,
            Some(Heard::Used) => {
                let again = self.pressed.elapsed() < ONE_PRESS;
                self.pressed = Instant::now();
                if !again && self.through.is_none() {
                    self.press(self.hand)?;
                }
            }
            Some(Heard::Hand(slot)) => self.hand = slot,
            Some(Heard::Sneaks) => self.leave_the_eyes()?,
            Some(Heard::Clicked(window, slot, button)) => {
                if let Some(p) = self.voice.nothing_at_the_pointer() {
                    self.send(p)?;
                }
                self.items()?;
                if window == i32::from(WINDOW)
                    && let Some(&i) = usize::try_from(slot).ok().and_then(|s| self.heads.get(s))
                {
                    self.send(self.voice.close())?;
                    if button == 1 {
                        self.see_through(i)?;
                    } else if let Some((place, _)) = self.shown[i] {
                        self.go(behind(place))?;
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn press(&mut self, slot: i16) -> io::Result<()> {
        match slot {
            PLAYERS => self.open_heads()?,
            SLOWER | FASTER => {
                self.speed =
                    if slot == SLOWER { self.speed.saturating_sub(1) } else { (self.speed + 1).min(SPEEDS.len() - 1) };
                self.items()?;
            }
            BACK => self.jump(self.now - JUMP)?,
            ON => self.jump(self.now + JUMP)?,
            PAUSE => self.pause()?,
            EARLIER | LATER => {
                let at = |m: &film::Mark| f64::from(m.tick) - LEAD;
                let marks = &self.film.marks;
                // (Back: not to the one that was just gone to.)
                let to = if slot == LATER {
                    marks.iter().map(at).find(|t| *t > self.now + 20.0)
                } else {
                    marks.iter().rev().map(at).find(|t| *t < self.now - 40.0)
                };
                match to {
                    Some(to) => self.jump(to)?,
                    None => self.say(b"\xC2\xA77No more evidence that way.")?,
                }
            }
            _ => return Ok(()),
        }
        self.tell_time(true)
    }

    fn pause(&mut self) -> io::Result<()> {
        if !self.playing && self.now >= self.end() {
            self.jump(0.0)?;
        }
        self.playing = !self.playing;
        self.items()
    }

    fn command(&mut self, line: &str) -> io::Result<()> {
        let mut words = line.trim_start_matches('/').split_whitespace();
        let (what, how) = (words.next().unwrap_or_default().to_ascii_lowercase(), words.next());
        match (what.as_str(), how) {
            ("pause" | "play", _) => self.pause()?,
            ("jump", Some(to)) if moment(to).is_some() => self.jump(moment(to).unwrap_or(self.now))?,
            ("speed", Some(speed)) if speed.parse::<f64>().is_ok_and(|s| SPEEDS.contains(&s)) => {
                let wanted = speed.parse().unwrap_or(1.0);
                self.speed = SPEEDS.iter().position(|s| *s == wanted).unwrap_or(self.speed);
                self.items()?;
            }
            _ => self.say(b"\xC2\xA77/pause, /jump 3:20, /speed 0.5 (0.1, 0.25, 0.5, 1, 2, or 4)")?,
        }
        self.tell_time(true)
    }

    fn open_heads(&mut self) -> io::Result<()> {
        let mut here: Vec<usize> = (0..self.shown.len()).filter(|i| self.shown[*i].is_some()).collect();
        let actors = &self.film.actors;
        here.sort_by_key(|i| (!actors[*i].who.local, actors[*i].who.name.to_ascii_lowercase()));
        here.truncate(HEADS);
        let lore: [&[u8]; 2] = [b"\xC2\xA77Left-click: go there", b"\xC2\xA77Right-click: see through their eyes"];
        let names: Vec<_> = here.iter().map(|i| [b"\xC2\xA7f", &actors[*i].who.name[..]].concat()).collect();
        self.heads = here;
        self.send_all(self.voice.heads(b"Players", &names, &lore))
    }

    /// What is in the viewer's hands.
    fn items(&mut self) -> io::Result<()> {
        let (state, name) = if self.playing { (Control::Runs, "Playing") } else { (Control::Stands, "\u{a7}cPaused") };
        let (hint, speed) = ("\u{a7}7", format!("now {}x", SPEEDS[self.speed]));
        let press = if self.playing { "click to pause" } else { "click to play" };
        let seconds = (JUMP / 20.0) as u8;
        let controls = [
            (PLAYERS, Control::Players, "Players", "go to them, or see through their eyes", 1),
            (SLOWER, Control::Slower, "Slower", &speed, 1),
            (BACK, Control::Jump, "Back", "10 seconds", seconds),
            (PAUSE, state, name, press, 1),
            (ON, Control::Jump, "Forward", "10 seconds", seconds),
            (FASTER, Control::Faster, "Faster", &speed, 1),
            (EARLIER, Control::Evidence, "Earlier evidence", "", 1),
            (LATER, Control::Evidence, "Later evidence", "", 1),
        ];
        for (slot, what, name, more, n) in controls {
            if slot < EARLIER || !self.film.marks.is_empty() {
                let line = if more.is_empty() { name.to_string() } else { format!("{name} {hint}\u{b7} {more}") };
                self.send(self.voice.control(slot, what, format!("\u{a7}f{line}").as_bytes(), n))?;
            }
        }
        Ok(())
    }

    fn say(&mut self, line: &[u8]) -> io::Result<()> {
        self.send(self.voice.says(line))
    }

    /// Over the items: the time and the speed; the bar of experience is how far it is.
    fn tell_time(&mut self, again: bool) -> io::Result<()> {
        let state = if self.playing { "\u{a7}f" } else { "\u{a7}ePaused \u{a7}f" };
        let line = format!(
            "{state}{} \u{a7}7/ {} \u{b7} {}x",
            String::from_utf8_lossy(&clock(self.now as u32)),
            String::from_utf8_lossy(&clock(self.film.ticks)),
            SPEEDS[self.speed]
        );
        if again || line != self.said {
            self.send(self.voice.tells(line.as_bytes()))?;
            let part = (self.now / self.end().max(1.0)) as f32;
            self.send(self.voice.progress(part.min(0.999)))?;
            self.said = line;
        }
        Ok(())
    }
}

/// A few steps behind and over somebody, looking at them.
fn behind(place: Place) -> Place {
    let way = f64::from(place.yaw) / 100.0;
    let [x, y, z] = place.pos();
    let (sin, cos) = way.to_radians().sin_cos();
    Place::new([x + sin * 4.0, y + 2.5, z - cos * 4.0], way as f32, 28.0)
}

/// The game takes no name with more than 16 characters.
fn short_name(name: &[u8]) -> &[u8] {
    match std::str::from_utf8(name) {
        Ok(t) => &name[..t.char_indices().nth(16).map_or(t.len(), |(at, _)| at)],
        Err(_) => b"?",
    }
}

/// Everybody has one of their own here: in a match two can have the same, and the viewer was in it.
fn uuid_of(n: usize) -> [u8; 16] {
    let mut id = *b"VigilF\x40\0\x80\0\0\0\0\0\0\0";
    id[12..].copy_from_slice(&(n as u32).to_be_bytes());
    id
}

fn clock(tick: u32) -> Vec<u8> {
    let s = tick / 20;
    format!("{}:{:02}", s / 60, s % 60).into_bytes()
}

/// `3:20` or `200`, in ticks.
fn moment(t: &str) -> Option<f64> {
    let (m, s) = t.split_once(':').unwrap_or(("0", t));
    let (m, s) = (m.parse::<u16>().ok()?, s.parse::<u16>().ok()?);
    Some((f64::from(m) * 60.0 + f64::from(s)) * 20.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::film::Server;
    use std::io::Read as _;
    use vigil_formats::film::{Head, Who, Writer};

    fn film() -> Film {
        let head = Head { game: b"1.8.9".to_vec(), mode: b"BED WARS".to_vec(), ..Head::default() };
        let mut w = Writer::new(Vec::new(), &head).unwrap();
        w.section((0, 0, 3), &[24 << 4; 4096]).unwrap();
        for id in 0..2 {
            let who = Who { id, name: format!("Player{id}").into_bytes(), local: id == 0, ..Who::default() };
            w.comes(&who, Place::new([8.0 + f64::from(id), 64.0, 8.0], 0.0, 0.0), Look::default());
        }
        for n in 1..=600 {
            w.tick(1).unwrap();
            w.is(1, Place::new([9.0, 64.0, 8.0 + f64::from(n) * 0.01], 0.0, 0.0), Look::default());
            if n == 300 {
                w.changes((0, 0, 3), &[(5, 0)]);
                w.hurt(1);
                w.mark(1, b"Reach");
            }
        }
        film::read(&w.end().unwrap()).unwrap()
    }

    struct Game {
        stream: TcpStream,
        buffer: Vec<u8>,
    }

    impl Game {
        fn joins(server: &Server, version: i32, wants: i32) -> Game {
            let stream = TcpStream::connect(("127.0.0.1", server.port())).unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
            let mut g = Game { stream, buffer: Vec::new() };
            g.says(Packet::new(0).var(version).text(b"localhost").short(1).var(wants));
            g
        }
        fn says(&mut self, p: Packet) {
            self.stream.write_all(&p.framed()).unwrap();
        }
        /// The next packet for which this is so. (The game's own limit does not hold for what it is sent.)
        #[track_caller]
        fn hears(&mut self, what: impl Fn(&[u8]) -> bool) -> Vec<u8> {
            let began = Instant::now();
            loop {
                assert!(began.elapsed() < Duration::from_secs(25), "this packet does not come");
                let mut r = Read(&self.buffer);
                if let Some(size) = r.var()
                    && let Some(p) = r.take(size as usize)
                {
                    let (p, rest) = (p.to_vec(), r.0.to_vec());
                    self.buffer = rest;
                    if what(&p) {
                        return p;
                    }
                    continue;
                }
                let mut piece = [0; 65536];
                let n = self.stream.read(&mut piece).unwrap();
                assert!(n > 0, "the server ended the connection");
                self.buffer.extend(&piece[..n]);
            }
        }
        fn presses(&mut self, slot: i16) {
            std::thread::sleep(ONE_PRESS + Duration::from_millis(30));
            self.says(Packet::new(9).short(slot));
            self.says(Packet::new(8).long(-1).byte(255).short(-1).bytes(&[0; 3]));
        }
    }

    fn has(p: &[u8], text: &str) -> bool {
        p.windows(text.len()).any(|w| w == text.as_bytes())
    }

    #[test]
    fn a_match_is_watched() {
        let server = Server::start(film(), 0).unwrap();
        let mut g = Game::joins(&server, 47, 2);
        g.says(Packet::new(0).text(b"Viewer"));
        assert!(has(&g.hears(|p| p[0] == 2), "Viewer"));
        assert_eq!(g.hears(|p| p[0] == 0x21)[1..12], [0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 8]);
        g.hears(|p| p[0] == 0x38 && has(p, "Player1"));
        g.hears(|p| p[0] == 0x0C && p[1..3] == [0xE9, 0x07]);
        g.presses(LATER);
        // Five seconds before the evidence: it comes at 0:15.
        g.hears(|p| p[0] == 2 && has(p, "0:10"));
        g.presses(FASTER);
        g.presses(FASTER);
        // Sandstone breaks, the block is gone, and somebody is hurt, all of it with its sound.
        assert_eq!(g.hears(|p| p[0] == 0x28)[1..], [0, 0, 7, 0xD1, 0, 0, 1, 0x40, 0xC0, 0, 0, 0, 0, 0, 0, 24, 0]);
        g.hears(|p| p[0] == 0x23 && p[9..] == [0]);
        assert_eq!(g.hears(|p| p[0] == 0x1A)[1..], [0, 0, 3, 0xE9, 2]);
        g.hears(|p| p[0] == 0x29 && has(p, "game.player.hurt"));
        g.hears(|p| p[0] == 2 && has(p, "Player1") && has(p, "Reach"));
        g.says(Packet::new(1).text(b"/jump 0:01"));
        g.hears(|p| p[0] == 0x21); // the block is there again
        g.hears(|p| p[0] == 2 && has(p, "0:01"));
        g.presses(PAUSE);
        g.hears(|p| p[0] == 2 && has(p, "Paused"));
        g.says(Packet::new(2).var(FIRST + 1).var(1));
        assert_eq!(g.hears(|p| p[0] == 0x43)[1..], [0xE9, 0x07]);
        g.says(Packet::new(0x0B).var(VIEWER).var(0).var(0));
        assert_eq!(g.hears(|p| p[0] == 0x43)[1..], [1]);
        g.presses(PLAYERS);
        g.hears(|p| p[0] == 0x30 && has(p, "Player0") && has(p, "Player1"));
        g.says(Packet::new(0x0E).byte(1).short(1).byte(0).short(1).byte(0).short(-1));
        g.hears(|p| p[0] == 0x2E);
        g.hears(|p| p[0] == 0x08);
        drop(server);
        g.hears(|p| p[0] == 0x40);
    }

    /// Every later version: what has to be told before there is a world, the order in which columns come, and where the world is.
    #[test]
    fn a_match_of_a_later_version_is_watched() {
        for version in ["1.21.11", "26.1.2", "26.2", "26.3", "26.4", "26.4.1"] {
            is_watched(version);
        }
    }

    fn is_watched(version: &str) {
        let n = super::super::numbers::Numbers::of(version.as_bytes()).unwrap();
        let head = Head { game: version.into(), low: -4, ..Head::default() };
        let mut w = Writer::new(Vec::new(), &head).unwrap();
        let sign = (0..=u16::MAX).find(|state| n.holds(*state) == Some(n.number("sign"))).unwrap();
        w.section((125, -94, 8), &std::array::from_fn(|i| if i == 0x123 { sign } else { 0 })).unwrap();
        let who = Who { name: b"You".to_vec(), local: true, ..Who::default() };
        w.comes(&who, Place::new([2008.0, 64.0, -1496.0], 0.0, 0.0), Look::default());
        w.tick(1).unwrap();
        w.changes((125, -94, 8), &[(0x123, 0)]);
        w.tick(1).unwrap();
        w.hurt(0);
        w.tick(400).unwrap();
        let server = Server::start(film::read(&w.end().unwrap()).unwrap(), 0).unwrap();
        let id = |name| n.packet("s", name);
        let mut g = Game::joins(&server, n.protocol as i32, 2);
        g.says(Packet::new(0).text(b"Viewer").bytes(&[0; 16]));
        assert!(has(&g.hears(|p| p[0] == 2), "Viewer"));
        g.says(Packet::new(3));
        g.hears(|p| p[0] == n.packet("c", "select_known_packs") && has(p, version));
        g.says(Packet::new(n.hears("select_known_packs").unwrap() as u8).var(0));
        g.hears(|p| p[0] == n.packet("c", "registry_data") && has(p, "worldgen/biome"));
        g.hears(|p| p[0] == n.packet("c", "update_tags"));
        g.hears(|p| p == [n.packet("c", "finish_configuration")]);
        g.says(Packet::new(n.hears("finish_configuration").unwrap() as u8));
        g.hears(|p| p[0] == id("login") && has(p, "overworld"));
        // The first thing that the game says in the world: before it, no column comes.
        g.says(Packet::new(0).var(1));
        let around = Packet::new(id("set_chunk_cache_center")).var(125).var(-94).framed();
        let first = g.hears(|p| p[0] == id("set_chunk_cache_center") || p[0] == id("level_chunk_with_light"));
        assert_eq!(first, around[1..]);
        let column = g.hears(|p| p[0] == id("level_chunk_with_light"));
        assert_eq!(column[1..9], [0, 0, 0, 125, 255, 255, 255, 162]);
        // The sign is listed: x 3, z 2, at 65.
        let kind = n.holds(sign).unwrap() as u8;
        assert!(column.windows(6).any(|w| w == [1, 0x32, 0, 65, kind, 0]));
        let gone = Packet::new(id("block_update")).spot([2003, 65, -1502]).var(0).framed();
        g.hears(|p| *p == gone[1..]);
        let hit = n.place("damage_type", "player_attack");
        assert!(hit > 0);
        let hit = Packet::new(id("damage_event")).var(FIRST).var(hit).var(0).var(0).yes(false).framed();
        g.hears(|p| *p == hit[1..]);
        g.hears(|p| p[0] == id("sound") && has(p, "minecraft:entity.player.hurt"));
        // Hits somebody, then sneaks.
        let hit = n.hears("attack").or(n.hears("interact")).unwrap() as u8;
        g.says(Packet::new(hit).var(FIRST).var(1).yes(false));
        let camera = |of| Packet::new(id("set_camera")).var(of).framed()[1..].to_vec();
        assert_eq!(g.hears(|p| p[0] == id("set_camera")), camera(FIRST));
        g.says(Packet::new(n.hears("player_input").unwrap() as u8).byte(32));
        assert_eq!(g.hears(|p| p[0] == id("set_camera")), camera(VIEWER));
        drop(server);
        g.hears(|p| p[0] == id("disconnect"));
    }

    /// Somebody walks, is hit, a block is placed and a pearl thrown; the board and the list of players change.
    #[test]
    fn what_is_heard_and_what_stands_beside() {
        // (All at once: each plays for five seconds.)
        std::thread::scope(|all| {
            for version in ["1.8.9", "1.21.11", "26.1.2", "26.2", "26.3", "26.4", "26.4.1"] {
                all.spawn(move || is_heard(version));
            }
        });
    }

    fn is_heard(version: &str) {
        let n = super::super::numbers::Numbers::of(version.as_bytes());
        // (A text as the version writes it.)
        let text =
            |t: &str| if n.is_some() { Packet::new(8).string(t.as_bytes()).framed()[1..].to_vec() } else { t.into() };
        let stone = if n.is_some() { 1 } else { 16 };
        let pearl = n.as_ref().map_or(14, |n| n.kinds.iter().position(|k| *k == "ender_pearl").unwrap() as u8);
        let mut w = Writer::new(Vec::new(), &Head { game: version.into(), ..Head::default() }).unwrap();
        w.section((0, 0, 3), &[stone; 4096]).unwrap();
        for id in 0..2 {
            let who = Who {
                id,
                name: format!("Player{id}").into_bytes(),
                local: id == 0,
                uuid: vec![id as u8],
                ..Who::default()
            };
            w.comes(&who, Place::new([8.0, 64.0, 2.0 + f64::from(id)], 0.0, 0.0), Look::default());
        }
        let row = |name: &str, id: u8, ping| film::Row {
            uuid: vec![id],
            name: name.into(),
            shown: text(&format!("[{name}]")),
            ping,
        };
        w.row(0, &row("Player1", 1, 33));
        w.row(1, &row("Guest", 9, 44));
        w.tab(&text("Welcome"), &text("Store"), &[1, 0]);
        w.board(&Board { title: text("DUELS"), lines: vec![(text("Kills"), text("3")), (text("Map"), text("2"))] });
        for i in 1..=100 {
            w.tick(1).unwrap();
            w.is(1, Place::new([8.0, 64.0, 3.0 + f64::from(i % 20) * 0.2], 0.0, 0.0), Look::default());
            match i {
                30 => {
                    w.swings(0);
                    w.changes((0, 0, 4), &[(0x35, stone)]);
                }
                45 => {
                    w.swings(0);
                    w.hurt(1);
                }
                55..=65 => {
                    let at = Place::new([8.0, 65.5, 3.0 + f64::from(i - 55)], 0.0, 0.0);
                    w.thing(5, film::Thing { kind: pearl, ..Default::default() }, at);
                }
                75 => {
                    w.row(1, &row("Guest", 9, 55));
                    w.board(&Board { title: text("DUELS"), lines: vec![(text("Kills"), text("4"))] });
                }
                85 => {
                    w.tab(&text("Welcome"), &text("Store"), &[0]);
                    w.board(&Board::default());
                }
                _ => {}
            }
        }
        let server = Server::start(film::read(&w.end().unwrap()).unwrap(), 0).unwrap();
        let protocol = n.as_ref().map_or(47, |n| n.protocol);
        let mut g = Game::joins(&server, protocol as i32, 2);
        let id = |old: u8, new: &'static str| n.as_ref().map_or(old, |n| n.packet("s", new));
        if let Some(n) = &n {
            g.says(Packet::new(0).text(b"Viewer").bytes(&[0; 16]));
            g.says(Packet::new(3));
            g.says(Packet::new(n.hears("select_known_packs").unwrap() as u8).var(0));
            g.says(Packet::new(n.hears("finish_configuration").unwrap() as u8));
            g.hears(|p| p[0] == id(0, "login") && has(p, "overworld"));
            g.says(Packet::new(0).var(1));
        } else {
            g.says(Packet::new(0).text(b"Viewer"));
        }
        let (board, line) = (id(0x3B, "set_objective"), id(0x3C, "set_score"));
        let (list, around) = (id(0x38, "player_info_update"), id(0x47, "tab_list"));
        g.hears(|p| p[0] == board && has(p, "DUELS"));
        g.hears(|p| p[0] == id(0x3D, "set_display_objective") && has(p, "film"));
        g.hears(|p| p[0] == line && has(p, "Kills"));
        g.hears(|p| p[0] == line && has(p, "Map"));
        g.hears(|p| p[0] == around && has(p, "Welcome") && has(p, "Store"));
        g.hears(|p| p[0] == list && has(p, "[Player1]"));
        g.hears(|p| p[0] == list && has(p, "[Guest]"));
        let sound = |old: &'static str, new: &'static str| {
            let name = if n.is_some() { new } else { old };
            move |p: &[u8]| p[0] == id(0x29, "sound") && has(p, name)
        };
        g.hears(sound("step.stone", "minecraft:block.stone.step"));
        g.hears(sound("dig.stone", "minecraft:block.stone.place"));
        g.hears(sound("game.player.hurt", "minecraft:entity.player.hurt"));
        if n.is_some() {
            g.hears(sound("", "minecraft:entity.player.attack.strong"));
        }
        g.hears(sound("random.bow", "minecraft:entity.ender_pearl.throw"));
        // One line fewer, and another number; the guest's ping; then the guest leaves, and there is no board.
        g.hears(|p| p[0] == line && has(p, "Kills"));
        if n.is_some() {
            g.hears(|p| p[0] == id(0, "reset_score") && has(p, "film"));
        } else {
            g.hears(|p| p[0] == 0x3E && has(p, "line1") && p.last() == Some(&1));
        }
        g.hears(|p| p[0] == list && has(p, "VigilL") && has(p, "[Guest]"));
        g.hears(|p| p[0] == board && p[1..] == *b"\x04film\x01");
        g.hears(|p| p[0] == id(0x38, "player_info_remove") && has(p, "VigilL"));
    }

    /// In the middle of its way a pearl is told its speed only: a new place would make it jump.
    #[test]
    fn a_pearl_flies_by_itself() {
        let head = Head { game: b"1.8.9".to_vec(), ..Head::default() };
        let mut w = Writer::new(Vec::new(), &head).unwrap();
        w.section((0, 0, 3), &[16; 4096]).unwrap();
        let who = Who { local: true, name: b"You".to_vec(), ..Who::default() };
        w.comes(&who, Place::new([8.0, 64.0, 8.0], 0.0, 0.0), Look::default());
        for n in 0..200 {
            w.tick(1).unwrap();
            // (After 100 ticks it is somewhere else at once.)
            let x = f64::from(n) * 0.1 + if n < 100 { 0.0 } else { 5.0 };
            w.thing(7, film::Thing { kind: 14, ..Default::default() }, Place::new([x, 70.0, 9.0], 0.0, 0.0));
        }
        let server = Server::start(film::read(&w.end().unwrap()).unwrap(), 0).unwrap();
        let mut g = Game::joins(&server, 47, 2);
        g.says(Packet::new(0).text(b"Viewer"));
        g.hears(|p| p[0] == 0x0E);
        let (mut placed, mut told) = (Vec::new(), 0);
        while told < 150 {
            match g.hears(|p| p[0] == 0x18 || p[0] == 0x12)[0] {
                0x12 => told += 1,
                _ => placed.push(told),
            }
        }
        assert!((5..=10).contains(&placed.len()), "a place now and then: {placed:?}");
    }

    #[test]
    fn who_only_asks_and_who_has_another_version() {
        let server = Server::start(film(), 0).unwrap();
        let mut g = Game::joins(&server, 47, 1);
        g.says(Packet::new(0));
        assert!(has(&g.hears(|p| p[0] == 0), "BED WARS"));
        g.says(Packet::new(1).long(7));
        assert_eq!(g.hears(|p| p[0] == 1), [1, 0, 0, 0, 0, 0, 0, 0, 7]);
        let mut g = Game::joins(&server, 774, 2);
        assert!(has(&g.hears(|_| true), "Watch it in 1.8.9"));
    }

    #[test]
    fn moments_and_names() {
        assert_eq!(
            (moment("3:20"), moment("45"), moment("x"), clock(4000)),
            (Some(4000.0), Some(900.0), None, b"3:20".to_vec())
        );
        assert_eq!(short_name("\u{a7}eA very long name".as_bytes()), "\u{a7}eA very long na".as_bytes());
        assert_eq!(uuid_of(258)[12..], [0, 0, 1, 2]);
    }
}
