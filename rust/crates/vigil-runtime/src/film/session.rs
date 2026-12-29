//! One viewer: joins, flies about in the film, and has its controls in the hand.

use super::wire::{self, PROTOCOL, Packet, Read, column, forget_column};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Read as _, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};
use vigil_formats::film::{self, Act, Actor, Film, Item, Look, Place, Sign, ThingSeen, World};

const VIEWER: i32 = 1;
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
const STEP: Duration = Duration::from_millis(50);
const SPEEDS: [f64; 6] = [0.1, 0.25, 0.5, 1.0, 2.0, 4.0];
const JUMP: f64 = 10.0 * 20.0;
/// Before a piece of evidence, so that one sees how it came to it (ticks).
const LEAD: f64 = 5.0 * 20.0;
/// The game says a held button again every 200 ms: that is one press.
const ONE_PRESS: Duration = Duration::from_millis(230);

const PLAYERS: i16 = 0;
const SLOWER: i16 = 2;
const BACK: i16 = 3;
const PAUSE: i16 = 4;
const ON: i16 = 5;
const FASTER: i16 = 6;
const EARLIER: i16 = 7;
const LATER: i16 = 8;
/// The window with the players' heads.
const WINDOW: u8 = 1;
const HEADS: usize = 54;

const DROPPED: u8 = 1;

/// The number that the protocol has for something that is no mob, by the one that the game has for it.
fn object(kind: u8) -> Option<u8> {
    Some(match kind {
        DROPPED => 2,
        10 => 60, // an arrow
        11 => 61, // a snowball
        12 => 63, // fireballs
        13 => 64,
        14 => 65,  // a pearl
        15 => 72,  // an eye of ender
        16 => 73,  // a potion
        17 => 75,  // a bottle of experience
        19 => 66,  // a wither's skull
        20 => 50,  // TNT
        22 => 76,  // a rocket
        41 => 1,   // a boat
        42 => 10,  // a minecart
        200 => 51, // a crystal
        _ => return None,
    })
}

fn is_a_mob(kind: u8) -> bool {
    (50..=120).contains(&kind)
}

fn flies(kind: u8) -> bool {
    (10..=22).contains(&kind)
}

fn ended() -> io::Error {
    io::Error::from(io::ErrorKind::UnexpectedEof)
}

pub fn serve(stream: TcpStream, film: &Film, stop: &AtomicBool) -> io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_nodelay(true)?;
    // Whoever does not read any more does not hold this up.
    stream.set_write_timeout(Some(Duration::from_secs(20)))?;
    let (told, packets) = channel();
    let mut from = stream.try_clone()?;
    let reader = std::thread::Builder::new().name("vigil-film-reader".into()).spawn(move || {
        let (mut buffer, mut piece) = (Vec::new(), [0; 4096]);
        while let Ok(n @ 1..) = from.read(&mut piece) {
            buffer.extend(&piece[..n]);
            loop {
                match wire::next(&mut buffer) {
                    Some(Some(packet)) => {
                        if told.send(packet).is_err() {
                            return;
                        }
                    }
                    Some(None) => break,
                    None => return,
                }
            }
        }
    })?;
    let mut s = Session::new(stream, film);
    let result = s.join(&packets, stop).and_then(|joined| if joined { s.run(&packets, stop) } else { Ok(()) });
    let _ = s.stream.shutdown(Shutdown::Both);
    let _ = reader.join();
    result
}

struct Session<'f> {
    stream: TcpStream,
    film: &'f Film,
    /// The moment that is shown, in ticks.
    now: f64,
    playing: bool,
    speed: usize,
    world: World,
    columns: BTreeSet<(i32, i32)>,
    sent: BTreeSet<(i32, i32)>,
    /// What each actor is shown as; `None`: not at all.
    shown: Vec<Option<(Place, Look)>>,
    /// Which things are shown, and where.
    things: BTreeMap<usize, Place>,
    /// Whose eyes the viewer sees through.
    through: Option<usize>,
    at: [f64; 3],
    hand: i16,
    pressed: Instant,
    /// Whom each head in the window means.
    heads: Vec<usize>,
    said: String,
}

impl<'f> Session<'f> {
    fn new(stream: TcpStream, film: &'f Film) -> Session<'f> {
        Session {
            stream,
            film,
            now: 0.0,
            playing: true,
            speed: 3,
            world: film.world_at(0),
            columns: film.world.keys().map(|(x, z, _)| (*x, *z)).collect(),
            sent: BTreeSet::new(),
            shown: vec![None; film.actors.len()],
            things: BTreeMap::new(),
            through: None,
            at: [0.0, 100.0, 0.0],
            hand: PAUSE,
            pressed: Instant::now(),
            heads: Vec::new(),
            said: String::new(),
        }
    }

    fn send(&mut self, p: Packet) -> io::Result<()> {
        self.stream.write_all(&p.framed())
    }

    // ── Coming in ──────────────────────────────────────────────────────────────────────────────

    /// No: they only asked for the list of servers, or have another version.
    fn join(&mut self, packets: &Receiver<Vec<u8>>, stop: &AtomicBool) -> io::Result<bool> {
        let next = || -> io::Result<Vec<u8>> {
            for _ in 0..100 {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                match packets.recv_timeout(Duration::from_millis(100)) {
                    Ok(p) => return Ok(p),
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    Err(_) => break,
                }
            }
            Err(ended())
        };
        let hello = next()?;
        let mut r = Read(&hello);
        let (kind, version) = (r.var().ok_or_else(ended)?, r.var().ok_or_else(ended)?);
        let wants = r.text().and_then(|_| r.short()).and_then(|_| r.var());
        match (kind, wants) {
            (0, Some(1)) => {
                next()?;
                let about = format!(
                    r#"{{"version":{{"name":"1.8.9","protocol":{PROTOCOL}}},"players":{{"max":1,"online":0}},"description":{}}}"#,
                    String::from_utf8_lossy(&wire::chat(&self.title()))
                );
                self.send(Packet::new(0).text(about.as_bytes()))?;
                let ping = next()?;
                self.send(Packet::new(1).bytes(ping.get(1..).unwrap_or_default()))?;
                return Ok(false);
            }
            (0, Some(2)) => {}
            _ => return Err(ended()),
        }
        if version != PROTOCOL {
            self.send(Packet::new(0).says(b"This match was recorded in 1.8.9. Watch it in 1.8.9."))?;
            return Ok(false);
        }
        let login = next()?;
        let name = Read(login.get(1..).unwrap_or_default()).text().filter(|n| n.len() <= 16).ok_or_else(ended)?;
        self.send(Packet::new(2).text(text_of(uuid_of(0)).as_bytes()).text(name))?;
        self.begin(name)?;
        Ok(true)
    }

    fn title(&self) -> Vec<u8> {
        let head = &self.film.head;
        let parts: Vec<&[u8]> = [&head.mode[..], &head.server[..]].into_iter().filter(|p| !p.is_empty()).collect();
        if parts.is_empty() { b"Vigil replay".to_vec() } else { parts.join(" \u{b7} ".as_bytes()) }
    }

    fn begin(&mut self, name: &[u8]) -> io::Result<()> {
        // (Adventure: nothing breaks. No other players in the list than the film's.)
        self.send(Packet::new(0x01).int(VIEWER).byte(2).byte(0).byte(0).byte(60).text(b"flat").yes(false))?;
        self.send(Packet::new(0x05).block([0, 64, 0]))?;
        self.send(Packet::new(0x03).long(0).long(-6000))?; // noon, and it stays
        self.send(Packet::new(0x38).var(0).var(1).bytes(&uuid_of(0)).text(name).var(0).var(2).var(0).yes(false))?;
        // One team with everybody in it: its members see each other when they are invisible, as shadows.
        self.send(team(0).text(b"").text(b"").text(b"").byte(2).text(b"always").byte(15).var(1).text(name))?;
        self.fly()?;
        let first = self.film.actors.iter().find(|a| a.who.local).or(self.film.actors.first());
        let start = first.map_or_else(|| self.middle(), |a| behind(a.place(f64::from(a.from))));
        self.go(start)?;
        for _ in 0..4 {
            self.bring_columns()?;
        }
        self.go(start)?;
        self.send(Packet::new(0x45).var(2).int(5).int(50).int(10))?;
        self.send(Packet::new(0x45).var(1).says(b"Right-click the items in your hand"))?;
        self.send(Packet::new(0x45).var(0).says(&self.title()))?;
        self.send(Packet::new(0x09).byte(PAUSE as u8))?;
        self.items()
    }

    /// Where the world is, if there is nobody to look at.
    fn middle(&self) -> Place {
        let (x, z) = self.columns.iter().nth(self.columns.len() / 2).copied().unwrap_or_default();
        Place::new([f64::from(x * 16 + 8), 100.0, f64::from(z * 16 + 8)], 0.0, 45.0)
    }

    fn fly(&mut self) -> io::Result<()> {
        self.send(Packet::new(0x2B).byte(3).float(2.0))?;
        self.send(Packet::new(0x39).byte(7).float(0.08).float(0.1))
    }

    fn go(&mut self, to: Place) -> io::Result<()> {
        self.at = to.pos();
        let [x, y, z] = self.at;
        let (yaw, pitch) = (to.yaw as f32 / 100.0, to.pitch as f32 / 100.0);
        self.send(Packet::new(0x08).double(x).double(y).double(z).float(yaw).float(pitch).byte(0))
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
                self.send(Packet::new(0x00).var(steps + 1))?;
            }
            steps = steps.wrapping_add(1) & 0x3FFF_FFFF;
            due += STEP;
            match due.checked_duration_since(Instant::now()) {
                Some(rest) => std::thread::sleep(rest),
                // The computer was busy, or slept: that time is not made up for.
                None => due = Instant::now(),
            }
        }
        self.send(Packet::new(0x40).says(b"Vigil closed this replay."))
    }

    fn end(&self) -> f64 {
        f64::from(self.film.ticks)
    }

    /// One step on.
    fn play(&mut self) -> io::Result<()> {
        let was = self.now as u32;
        self.now = (self.now + SPEEDS[self.speed]).min(self.end());
        let now = self.now as u32;
        self.change_blocks(was, now)?;
        self.show(Some(was))?;
        self.show_things()?;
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

    fn change_blocks(&mut self, was: u32, now: u32) -> io::Result<()> {
        let film = self.film;
        let changes = film.changes_between(was, now);
        film::apply(&mut self.world, changes);
        let mut again = BTreeSet::new();
        for c in changes {
            let (x, z, y) = c.spot;
            if self.columns.insert((x, z)) || !self.sent.contains(&(x, z)) {
                continue;
            }
            if changes.len() > 256 {
                again.insert((x, z));
                continue;
            }
            let at = i32::from(c.at);
            let place = [x * 16 + (at & 15), i32::from(y) * 16 + (at >> 8), z * 16 + (at >> 4 & 15)];
            self.send(Packet::new(0x23).block(place).var(i32::from(c.block)))?;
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
            let other = |(x, z): &(i32, i32)| (0..16).any(|y| self.world.get(&(*x, *z, y)) != before.get(&(*x, *z, y)));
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
        if let Some(i) = self.through {
            if self.shown[i].is_some() {
                self.send(Packet::new(0x43).var(FIRST + i as i32))?;
            } else {
                self.leave_the_eyes()?;
            }
        }
        self.tell_time(true)
    }

    // ── The world ──────────────────────────────────────────────────────────────────────────────

    fn send_column(&mut self, x: i32, z: i32) -> io::Result<()> {
        let there: Vec<_> = (0..16).filter_map(|y| Some((y, &**self.world.get(&(x, z, y))?))).collect();
        // (A column without anything in it would tell the game to forget it.)
        let air = [0; 4096];
        let p = if there.is_empty() { column(x, z, &[(0, &air)]) } else { column(x, z, &there) };
        self.sent.insert((x, z));
        self.send(p)?;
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
        let block =
            u8::try_from(y >> 4).ok().and_then(|part| self.world.get(&(column.0, column.1, part))).map(|part| {
                let at = (y & 15) << 8 | (z & 15) << 4 | x & 15;
                part[at as usize] >> 4
            });
        if !self.sent.contains(&column) || !matches!(block, Some(63 | 68)) {
            return Ok(());
        }
        let p = sign.lines.iter().fold(Packet::new(0x33).block(sign.at), |p, line| p.says(line));
        self.send(p)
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
            let place = if t.here(now) { t.place(now) } else { Place::default() };
            if !t.here(now) || !near(&place) {
                if self.things.remove(&i).is_some() {
                    self.send(Packet::new(0x13).var(1).var(THINGS + i as i32))?;
                }
                continue;
            }
            match self.things.insert(i, place) {
                None => {
                    if !self.spawn_thing(i, t, place)? {
                        self.things.remove(&i);
                    }
                }
                Some(before) if before != place => self.move_thing(i, place)?,
                Some(_) => {}
            }
        }
        Ok(())
    }

    fn forget_things(&mut self) -> io::Result<()> {
        for i in std::mem::take(&mut self.things).into_keys() {
            self.send(Packet::new(0x13).var(1).var(THINGS + i as i32))?;
        }
        Ok(())
    }

    fn hold_things(&mut self) -> io::Result<()> {
        let flying: Vec<_> =
            self.things.iter().map(|(i, p)| (*i, *p)).filter(|(i, _)| flies(self.film.things[*i].thing.kind)).collect();
        flying.into_iter().try_for_each(|(i, place)| self.move_thing(i, place))
    }

    fn move_thing(&mut self, i: usize, place: Place) -> io::Result<()> {
        let yaw = f64::from(place.yaw) / 100.0;
        let id = THINGS + i as i32;
        self.send(Packet::new(0x18).var(id).at(place.pos()).angle(yaw).angle(0.0).yes(false))?;
        if is_a_mob(self.film.things[i].thing.kind) { self.send(Packet::new(0x19).var(id).angle(yaw)) } else { Ok(()) }
    }

    /// No: the game cannot be shown one of these.
    fn spawn_thing(&mut self, i: usize, t: &ThingSeen, place: Place) -> io::Result<bool> {
        let (id, yaw) = (THINGS + i as i32, f64::from(place.yaw) / 100.0);
        // (How it flies, for an arrow points that way: in 1/8000 of a block a tick.)
        let next = t.places.iter().find(|p| p.0 > self.now as u32);
        let speed = next.map_or([0i16; 3], |(tick, next)| {
            let ticks = f64::from(*tick - self.now as u32);
            let (a, b) = (place.pos(), next.pos());
            [0, 1, 2].map(|k| ((b[k] - a[k]) / ticks * 8000.0).clamp(-31_200.0, 31_200.0) as i16)
        });
        let fast = |p: Packet| speed.iter().fold(p, |p, v| p.short(*v));
        if is_a_mob(t.thing.kind) {
            let p = Packet::new(0x0F).var(id).byte(t.thing.kind).at(place.pos()).angle(yaw).angle(0.0).angle(yaw);
            self.send(fast(p).byte(127))?;
            return Ok(true);
        }
        let Some(kind) = object(t.thing.kind) else { return Ok(false) };
        self.send(fast(Packet::new(0x0E).var(id).byte(kind).at(place.pos()).angle(0.0).angle(yaw).int(1)))?;
        if t.thing.kind == DROPPED {
            // Which item it is: the entity's tenth value, an item (5).
            self.send(Packet::new(0x1C).var(id).byte(5 << 5 | 10).item(&t.thing.item, b"", &[]).byte(127))?;
        }
        Ok(true)
    }

    /// Those near the viewer that are missing, the nearest first; and the far ones go.
    fn bring_columns(&mut self) -> io::Result<()> {
        let (cx, cz) = ((self.at[0] / 16.0).floor() as i32, (self.at[2] / 16.0).floor() as i32);
        let off = |(x, z): (i32, i32)| (i64::from(x) - i64::from(cx)).abs().max((i64::from(z) - i64::from(cz)).abs());
        let gone: Vec<_> = self.sent.iter().copied().filter(|c| off(*c) > i64::from(FAR)).collect();
        for c in gone {
            self.sent.remove(&c);
            self.send(forget_column(c.0, c.1))?;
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
            self.send(Packet::new(0x13).var(1).var(FIRST + i as i32))?;
            self.send(Packet::new(0x38).var(4).var(1).bytes(&uuid_of(i + 1)))?;
        }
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
                Some((before, _)) if before != place => {
                    let (yaw, pitch) = (f64::from(place.yaw) / 100.0, f64::from(place.pitch) / 100.0);
                    self.send(Packet::new(0x18).var(id).at(place.pos()).angle(yaw).angle(pitch).yes(true))?;
                    self.send(Packet::new(0x19).var(id).angle(yaw))?;
                }
                Some(_) => {}
            }
            let looked = was.map(|w| w.1);
            if looked.is_some_and(|l| l.flags != look.flags) {
                self.send(metadata(Packet::new(0x1C).var(id), look.flags))?;
            }
            for (slot, item) in look.items.iter().enumerate() {
                if looked.map_or(item.id > 0, |l| l.items[slot] != *item) {
                    self.send(Packet::new(0x04).var(id).short(slot as i16).item(item, b"", &[]))?;
                }
            }
            for (_, act) in since.map_or(&[][..], |since| a.acts_between(since, tick)) {
                self.send(match act {
                    Act::Swings => Packet::new(0x0B).var(id).byte(0),
                    Act::Hurt => Packet::new(0x1A).int(id).byte(2),
                })?;
            }
            if self.through == Some(i) {
                self.at = place.pos();
            }
        }
        Ok(())
    }

    fn spawn(&mut self, i: usize, a: &Actor, place: Place, look: Look) -> io::Result<()> {
        let uuid = uuid_of(i + 1);
        let name = short_name(&a.who.name);
        let p = Packet::new(0x38).var(0).var(1).bytes(&uuid).text(name);
        let p = match &a.who.skin {
            Some((value, signature)) => p.var(1).text(b"textures").text(value).yes(true).text(signature),
            None => p.var(0),
        };
        self.send(p.var(0).var(0).yes(false))?;
        self.send(team(3).var(1).text(name))?;
        let (yaw, pitch) = (f64::from(place.yaw) / 100.0, f64::from(place.pitch) / 100.0);
        let held = look.items[0].id.clamp(0, i32::from(i16::MAX)) as i16;
        let p =
            Packet::new(0x0C).var(FIRST + i as i32).bytes(&uuid).at(place.pos()).angle(yaw).angle(pitch).short(held);
        self.send(metadata(p, look.flags))?;
        self.send(Packet::new(0x19).var(FIRST + i as i32).angle(yaw))
    }

    fn see_through(&mut self, i: usize) -> io::Result<()> {
        if self.shown.get(i).is_none_or(Option::is_none) {
            return Ok(());
        }
        self.through = Some(i);
        self.send(Packet::new(0x2B).byte(3).float(3.0))?;
        self.send(Packet::new(0x43).var(FIRST + i as i32))?;
        let line = [b"\xC2\xA7f", &self.film.actors[i].who.name[..], b" \xC2\xA77\xC2\xB7 Sneak to leave"].concat();
        self.say(&line)
    }

    fn leave_the_eyes(&mut self) -> io::Result<()> {
        let Some(i) = self.through.take() else { return Ok(()) };
        self.send(Packet::new(0x43).var(VIEWER))?;
        self.fly()?;
        self.go(behind(self.film.actors[i].place(self.now)))?;
        self.items()
    }

    // ── The controls ───────────────────────────────────────────────────────────────────────────

    fn hears(&mut self, packet: &[u8]) -> io::Result<()> {
        let mut r = Read(packet);
        let Some(kind) = r.var() else { return Ok(()) };
        match kind {
            0x01 => {
                if let Some(line) = r.text() {
                    self.command(&String::from_utf8_lossy(line))?;
                }
            }
            // Hits somebody, or clicks on them.
            0x02 => {
                if let (Some(id), Some(0 | 1)) = (r.var(), r.var())
                    && self.through.is_none()
                    && let Some(i) = (id as usize).checked_sub(FIRST as usize)
                {
                    self.pressed = Instant::now(); // (the item in the hand is not meant)
                    self.see_through(i)?;
                }
            }
            0x04 | 0x06 if self.through.is_none() => {
                if let (Some(x), Some(y), Some(z)) = (r.double(), r.double(), r.double()) {
                    self.at = [x, y, z].map(|v| v.clamp(-3e7, 3e7));
                }
            }
            // Threw something away: it comes back.
            0x07 if r.byte().is_some_and(|what| what == 3 || what == 4) => self.items()?,
            0x08 => {
                let again = self.pressed.elapsed() < ONE_PRESS;
                self.pressed = Instant::now();
                if !again && self.through.is_none() {
                    self.press(self.hand)?;
                }
            }
            0x09 => self.hand = r.short().unwrap_or(self.hand),
            // Sneaks.
            0x0B if r.var().is_some() && r.var() == Some(0) => self.leave_the_eyes()?,
            0x0E => {
                let (window, slot, button) = (r.byte(), r.short(), r.byte());
                self.send(Packet::new(0x2F).byte(255).short(-1).short(-1))?;
                self.items()?;
                if window == Some(WINDOW)
                    && let Some(&i) = slot.and_then(|s| self.heads.get(usize::try_from(s).ok()?))
                {
                    self.send(Packet::new(0x2E).byte(WINDOW))?;
                    if button == Some(1) {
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
            }
            _ => self.say(b"\xC2\xA77/pause, /jump 3:20, /speed 0.5 (0.1, 0.25, 0.5, 1, 2 or 4)")?,
        }
        self.tell_time(true)
    }

    fn open_heads(&mut self) -> io::Result<()> {
        let mut here: Vec<usize> = (0..self.shown.len()).filter(|i| self.shown[*i].is_some()).collect();
        let actors = &self.film.actors;
        here.sort_by_key(|i| (!actors[*i].who.local, actors[*i].who.name.to_ascii_lowercase()));
        here.truncate(HEADS);
        let size = here.len().div_ceil(9).max(1) * 9;
        let head = Item { id: 397, data: 3, ..Item::default() };
        let lore: [&[u8]; 2] = [b"\xC2\xA77Left-click: go there", b"\xC2\xA77Right-click: see through their eyes"];
        let open = Packet::new(0x2D).byte(WINDOW).text(b"minecraft:chest").says(b"Players").byte(size as u8);
        let mut p = Packet::new(0x30).byte(WINDOW).short(size as i16);
        for i in 0..size {
            p = match here.get(i) {
                Some(&i) => p.item(&head, &[b"\xC2\xA7f", &actors[i].who.name[..]].concat(), &lore),
                None => p.item(&Item::default(), b"", &[]),
            };
        }
        self.heads = here;
        self.send(open)?;
        self.send(p)
    }

    /// What is in the viewer's hands: slots 36 to 44 of their inventory.
    fn items(&mut self) -> io::Result<()> {
        let controls: [(i16, i32, i32, &str); 8] = [
            (PLAYERS, 345, 0, "Players"),
            (SLOWER, 341, 0, "Slower"),
            (BACK, 262, 0, "Back 10 seconds"),
            (PAUSE, 351, if self.playing { 8 } else { 10 }, if self.playing { "Pause" } else { "Play" }),
            (ON, 262, 0, "Forward 10 seconds"),
            (FASTER, 353, 0, "Faster"),
            (EARLIER, 340, 0, "Earlier evidence"),
            (LATER, 340, 0, "Later evidence"),
        ];
        for (slot, id, data, name) in controls {
            if slot >= EARLIER && self.film.marks.is_empty() {
                continue;
            }
            let item = Item { id, data, ..Item::default() };
            let name = format!("\u{a7}f{name}");
            self.send(Packet::new(0x2F).byte(0).short(36 + slot).item(&item, name.as_bytes(), &[]))?;
        }
        Ok(())
    }

    fn say(&mut self, line: &[u8]) -> io::Result<()> {
        self.send(Packet::new(0x02).says(line).byte(0))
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
            self.send(Packet::new(0x02).says(line.as_bytes()).byte(2))?;
            let part = (self.now / self.end().max(1.0)) as f32;
            self.send(Packet::new(0x1F).float(part.min(0.999)).var(0).var(0))?;
            self.said = line;
        }
        Ok(())
    }
}

fn team(what: u8) -> Packet {
    Packet::new(0x3E).text(b"film").byte(what)
}

/// The flags that the game shows of a player, their health, and both layers of the skin.
fn metadata(p: Packet, flags: u8) -> Packet {
    let bits = [(film::BURNS, 1), (film::SNEAKS, 2), (film::SPRINTS, 8), (film::USES, 16), (film::INVISIBLE, 32)];
    let shown = bits.iter().filter(|(f, _)| flags & f != 0).fold(0, |all, (_, bit)| all | bit);
    p.byte(0).byte(shown).byte(3 << 5 | 6).float(20.0).byte(10).byte(127).byte(127)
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

fn text_of(id: [u8; 16]) -> String {
    let hex: String = id.iter().map(|b| format!("{b:02x}")).collect();
    [&hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..]].join("-")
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
    use vigil_formats::film::{Head, Who, Writer};

    fn film() -> Film {
        let head = Head { game: b"1.8.9".to_vec(), mode: b"BED WARS".to_vec(), ..Head::default() };
        let mut w = Writer::new(Vec::new(), &head).unwrap();
        w.section((0, 0, 3), &[24 << 4; 4096]);
        for id in 0..2 {
            let who = Who { id, name: format!("Player{id}").into_bytes(), local: id == 0, ..Who::default() };
            w.comes(&who, Place::new([8.0 + f64::from(id), 64.0, 8.0], 0.0, 0.0), Look::default());
        }
        for n in 1..=600 {
            w.tick(1).unwrap();
            w.is(1, Place::new([9.0, 64.0, 8.0 + f64::from(n) * 0.01], 0.0, 0.0), Look::default());
            if n == 300 {
                w.changes((0, 0, 3), &[(5, 0)]);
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
        fn hears(&mut self, what: impl Fn(&[u8]) -> bool) -> Vec<u8> {
            loop {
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
        g.hears(|p| p[0] == 0x23 && p[9..] == [0]);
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
        assert_eq!(text_of(uuid_of(258)), "56696769-6c46-4000-8000-000000000102");
    }
}
