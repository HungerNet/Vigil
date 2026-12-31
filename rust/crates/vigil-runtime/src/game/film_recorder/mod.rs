//! Records a whole match to be watched again (`crate::film`): the world around the player, and everybody in it.
//!
//! What it asks the game is another thing in each version ([`Eyes`]): [`old`] is 1.8.9, `modern::film` 1.21.11 and later.
//! The game's thread only reads: each part of the world comes out of the game in one piece and is compared with what was there before.
//! Everything that asks the disk, packing and writing are done by a thread of its own: another drive can sleep for seconds.
//! What there is to read is spread over the ticks, and a tick ends its part when it has had its time ([`BUDGET`]).

mod old;

use super::modern;
use crate::{log, names, replay_files};
use std::collections::{HashMap, HashSet};
use std::fmt::Debug;
use std::fs::File;
use std::io::{self, BufWriter};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use vigil_formats::film::{self, Board, Head, Item, Look, MOST_ROWS, Place, Row, Section, Spot, Thing, Who, Writer};
use vigil_formats::trace::{PlayerFrame, WorldFrame};
use vigil_jni::jni::{Jni, Obj, jni_failed};

/// How far around the player the world is read (columns).
const AROUND: i32 = 8;
/// In a world deeper than 1.8.9's: what lies this many sections below the viewer comes when they go down there.
const BELOW: i32 = 4;
/// How many blocks with something in them are passed over at once on the way to the next sign.
pub(super) const TILES_A_STEP: i32 = 32;
/// Of them so many each tick: all of them in a little more than a second.
const COLUMNS_A_TICK: usize = 12;
/// Of so many rounds through them, one reads everything, and the others only what is not as it was at a glance.
const WHOLE_ROUND: usize = 4;
/// More parts of the world than this are not kept (8 KB each in memory).
const MOST_SECTIONS: usize = 12_000;
/// What somebody wears is read that often (ticks); what they hold, always.
const WORN_EVERY: i32 = 10;
/// A film that is as long or as large, or has as much of the world in it, ends, and another one begins (ticks, bytes, sections).
const LARGEST: u64 = 256 << 20;
const MOST_WRITTEN: usize = 20_000;
/// The game's thread gives reading the world so much of a tick. Only what somebody may just have built does not wait for it.
const BUDGET: Duration = Duration::from_micros(300);
/// And so much what is no player, and the signs: among very many, each comes less often.
const THINGS_BUDGET: Duration = Duration::from_micros(250);
const SIGNS_BUDGET: Duration = Duration::from_micros(80);
/// What is no player is looked for that often (ticks), as far away (blocks), and so many of them.
const THINGS_EVERY: u32 = 2;
const THINGS_NEAR: f64 = 64.0;
const MOST_THINGS: usize = 200;
/// So many blocks with something in them are asked each tick whether they are a sign.
const SIGNS_A_TICK: usize = 24;
/// The board at the side of the screen is read that often (ticks). Of the list of players so many are read each tick, and it has no more of them.
const BOARD_EVERY: u32 = 10;
const ROWS_A_TICK: i32 = 8;
const MOST_LISTED: usize = 80;
/// A text that is longer is left out (bytes).
pub(super) const LONGEST_TEXT: usize = 4096;
/// No world is higher (sections).
pub(super) const MOST_HIGH: i32 = 64;

/// The world the player is in (another one is another film): how deep the world goes and how high (sections), and which of the game's worlds it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Ground {
    pub low: i32,
    pub high: i32,
    pub dimension: Vec<u8>,
}

impl Ground {
    /// The sections that are read from this height: a bit for each.
    fn near(&self, height: f64) -> u64 {
        let lowest = if self.high > 16 { (height / 16.0).floor() as i32 - self.low - BELOW } else { 0 };
        u64::MAX << lowest.clamp(0, 63)
    }
}

/// A section of the world, as the game gave it.
pub(super) enum Part<'a> {
    Blocks(&'a Section),
    /// As a server would send it: the film's own thread reads it ([`modern::film::blocks`]).
    Packed(&'a [u8]),
}

/// What came of looking for a sign.
pub(super) enum Step {
    Sign([i32; 3], [Vec<u8>; 4]),
    Other,
    /// There is nothing to look at.
    Nothing,
}

/// What each section looked like at a glance, where the version has one that costs less than reading it.
#[derive(Debug, Default)]
pub(super) struct Glances {
    seen: HashMap<Spot, u64>,
    /// Everything is read, whatever a glance says. (A server can send a part of the world again with other blocks in the same pattern.)
    all: bool,
}

impl Glances {
    /// Whether this section has to be read.
    pub(super) fn is_new(&mut self, spot: Spot, glance: Option<u64>) -> bool {
        let same = match glance {
            Some(print) => self.seen.insert(spot, print) == Some(print),
            None => {
                self.seen.remove(&spot);
                false
            }
        };
        self.all || !same
    }
}

/// The list of players as it begins: what is over and under it, and how many are in it.
pub(super) struct List {
    pub header: Vec<u8>,
    pub footer: Vec<u8>,
    pub count: i32,
}

/// How a version of the game is asked. Whatever these return is a local reference, or null.
pub(super) trait Eyes: Debug + Send {
    /// Without this there is nothing to watch.
    fn missing(&self) -> Option<&'static str>;
    fn world(&self, env: &dyn Jni, mc: Obj) -> Obj;
    fn ground(&self, env: &dyn Jni, world: Obj) -> Ground;

    /// The players: a list, how many are in it, one of them, and their number.
    fn players(&self, env: &dyn Jni, world: Obj) -> Obj;
    fn count(&self, env: &dyn Jni, list: Obj) -> i32;
    fn at(&self, env: &dyn Jni, list: Obj, i: i32) -> Obj;
    fn id(&self, env: &dyn Jni, e: Obj) -> i32;
    /// What is true of a player beside what the checks know (`film::GLIDES`, …).
    fn also(&self, _env: &dyn Jni, _e: Obj) -> u8 {
        0
    }
    /// As in `Look::items`; the version has the first `slots`.
    fn item(&self, env: &dyn Jni, e: Obj, slot: usize) -> Item;
    fn slots(&self) -> usize;
    /// Mojang's text about the skin, and its signature.
    fn skin(&self, env: &dyn Jni, e: Obj) -> Option<(Vec<u8>, Vec<u8>)>;

    /// The sections of a column that `which` has a bit for, from below. Those that are as they were by `glances` can be left out.
    fn column(
        &mut self,
        env: &dyn Jni,
        world: Obj,
        at: (i32, i32),
        which: u64,
        glances: &mut Glances,
        part: &mut dyn FnMut(u8, Part<'_>),
    );

    /// How many things there are; `anew`: another round begins, and the list may be another one.
    fn things(&mut self, env: &dyn Jni, world: Obj, anew: bool) -> i32;
    fn thing(&self, env: &dyn Jni, i: i32) -> Obj;
    /// What it is; `None`: nothing for a film.
    fn what(&mut self, env: &dyn Jni, e: Obj) -> Option<Thing>;
    fn stands(&self, env: &dyn Jni, e: Obj) -> Option<([f64; 3], f32)>;

    /// The next block of those near this column that could be a sign.
    fn next_sign(&mut self, env: &dyn Jni, world: Obj, near: (i32, i32)) -> Step;

    /// The board at the side of the screen, empty if there is none; `None`: it could not be read.
    fn board(&mut self, env: &dyn Jni, mc: Obj) -> Option<Board>;
    /// The list of players, anew.
    fn list(&mut self, env: &dyn Jni, mc: Obj) -> Option<List>;
    /// One of them, and by what the game sorts them; the same for all: they are in order.
    fn row(&mut self, env: &dyn Jni, i: i32) -> Option<(Row, Vec<u8>)>;

    /// The film has ended: whatever is kept of the game goes.
    fn release(&mut self, _env: &dyn Jni) {}
}

/// What the writing thread is told.
enum Say {
    Tick(u32),
    Section(Spot, Box<Section>),
    Changes(Spot, Vec<(u16, u16)>),
    /// A section that is another one now, as the game packs it; and which columns are near no more.
    Packed(Spot, Vec<u8>),
    Near(i32, i32),
    Comes(Who, Place, Look),
    Is(i32, Place, Look),
    Goes(i32),
    Swings(i32),
    Hurt(i32),
    Mark(i32, Vec<u8>),
    Thing(i32, Thing, Place),
    ThingGoes(i32),
    Said(Vec<u8>),
    Sign([i32; 3], [Vec<u8>; 4]),
    Board(Board),
    Row(u32, Row),
    Tab(Vec<u8>, Vec<u8>, Vec<u32>),
    /// A line of what the checks saw.
    Line(Vec<u8>),
}

/// The films that are being written now.
pub type Open = Arc<Mutex<Vec<PathBuf>>>;

/// Where a film goes, and what it begins with.
#[expect(missing_debug_implementations, reason = "a closure has none")]
pub struct Order {
    /// Finds the folder and makes room in it; the film's thread asks.
    pub folder: Box<dyn FnOnce() -> PathBuf + Send>,
    /// What it is called, without the ending; it gets a number if another one has that name.
    pub name: String,
    pub head: Head,
    /// As long as this one may be (ticks).
    pub longest: u32,
}

/// The thread of a film: from an empty file to a whole one. What there is to say about it.
fn film(order: Order, said: &Receiver<Say>, open: &Open) -> io::Result<String> {
    let locked = || open.lock().unwrap_or_else(PoisonError::into_inner);
    let folder = (order.folder)();
    std::fs::create_dir_all(&folder)?;
    let file = replay_files::free(&folder, &order.name);
    locked().push(file.clone());
    let done = File::create_new(&file).and_then(|f| {
        let w = Writer::new(BufWriter::new(f), &order.head)?;
        write(w, said, order.longest)
    });
    locked().retain(|f| *f != file);
    match done {
        // Nothing of the world: there is nothing to see in it.
        Ok((_, 0)) => {
            std::fs::remove_file(&file)?;
            Ok("nothing was seen, and it is gone".into())
        }
        Ok((bytes, sections)) => Ok(format!("{}: {sections} parts of the world, {bytes} bytes", file.display())),
        Err(why) => Err(why),
    }
}

fn write(mut w: Writer<BufWriter<File>>, said: &Receiver<Say>, longest: u32) -> io::Result<(u64, usize)> {
    let mut sections = 0;
    let mut kept = Kept::default();
    // (What it has can be watched, also where the disk is full.)
    while let Ok(say) = said.recv() {
        match say {
            Say::Tick(n) => {
                w.tick(n)?;
                if w.ticks() >= longest || w.bytes() >= LARGEST || sections >= MOST_WRITTEN {
                    break;
                }
            }
            Say::Section(spot, blocks) => {
                sections += 1;
                w.section(spot, &blocks)?;
            }
            Say::Changes(spot, blocks) => w.changes(spot, &blocks),
            Say::Packed(spot, bytes) => match modern::film::blocks(&bytes).and_then(|now| kept.follow(spot, &now)) {
                Some(New::Section(blocks)) => {
                    sections += 1;
                    w.section(spot, &blocks)?;
                }
                Some(New::Changes(blocks)) => w.changes(spot, &blocks),
                None => {}
            },
            Say::Near(x, z) => kept.forget((x, z)),
            Say::Comes(who, place, look) => w.comes(&who, place, look),
            Say::Is(id, place, look) => w.is(id, place, look),
            Say::Goes(id) => w.goes(id),
            Say::Swings(id) => w.swings(id),
            Say::Hurt(id) => w.hurt(id),
            Say::Mark(id, what) => w.mark(id, &what),
            Say::Thing(id, thing, place) => w.thing(id, thing, place),
            Say::ThingGoes(id) => w.thing_goes(id),
            Say::Said(line) => w.said(&whole(line)),
            Say::Sign(at, lines) => w.sign(at, &lines.map(whole)),
            Say::Board(board) => w.board(&board),
            Say::Row(n, row) => w.row(n, &row),
            Say::Tab(header, footer, rows) => w.tab(&header, &footer, &rows),
            Say::Line(line) => w.line(&line)?,
        }
    }
    let file = w.end()?.into_inner().map_err(io::IntoInnerError::into_error)?;
    Ok((file.metadata()?.len(), sections))
}

/// Java gives what lies beyond 16 bits, such as an emoji, as two halves of three bytes each: as one character again.
pub(super) fn whole(line: Vec<u8>) -> Vec<u8> {
    let half = |i: usize, first: u8| match line.get(i..i + 3) {
        Some(&[0xED, b, c]) if b & 0xF0 == first && c & 0xC0 == 0x80 => {
            Some(u32::from(b & 15) << 6 | u32::from(c & 63))
        }
        _ => None,
    };
    if !line.contains(&0xED) {
        return line;
    }
    let (mut out, mut i) = (Vec::with_capacity(line.len()), 0);
    while i < line.len() {
        let both = half(i, 0xA0).zip(half(i + 3, 0xB0));
        if let Some(c) = both.and_then(|(high, low)| char::from_u32(0x1_0000 + (high << 10) + low)) {
            out.extend(c.encode_utf8(&mut [0; 4]).as_bytes());
            i += 6;
        } else {
            out.push(line[i]);
            i += 1;
        }
    }
    out
}

#[derive(Debug, Default)]
struct Seen {
    swing: Option<i32>,
    hurt: i32,
    items: [Item; 6],
}

/// The world as the film has it.
#[derive(Debug, Default)]
struct Kept {
    sections: HashMap<Spot, Box<Section>>,
    /// Those that were nothing but air when they were seen: what is built there comes when it is built.
    air: HashSet<Spot>,
    /// Those that the film has, also those that are forgotten here.
    written: HashSet<Spot>,
}

enum New {
    Section(Box<Section>),
    Changes(Vec<(u16, u16)>),
}

impl Kept {
    /// What the film does not have of this section.
    fn follow(&mut self, spot: Spot, now: &Section) -> Option<New> {
        let full = self.sections.len() >= MOST_SECTIONS;
        match self.sections.get_mut(&spot) {
            Some(before) if **before == *now => None,
            Some(before) => {
                let changes = differences(before, now);
                before.copy_from_slice(now);
                Some(New::Changes(changes))
            }
            None if now.iter().all(|b| *b == 0) && !self.written.contains(&spot) => {
                self.air.insert(spot);
                None
            }
            None if full => None,
            None => {
                self.sections.insert(spot, Box::new(*now));
                self.written.insert(spot);
                Some(if self.air.remove(&spot) {
                    New::Changes(differences(&[0; 4096], now))
                } else {
                    New::Section(Box::new(*now))
                })
            }
        }
    }

    /// Far away parts are forgotten: whoever travels does not fill the memory. (Seen again, they are written again.)
    fn forget(&mut self, here: (i32, i32)) {
        self.sections.retain(|s, _| is_near(s, here));
        self.air.retain(|s| is_near(s, here));
    }
}

fn is_near(s: &Spot, (x, z): (i32, i32)) -> bool {
    (s.0 - x).abs() <= AROUND + 2 && (s.1 - z).abs() <= AROUND + 2
}

/// Tells one section from another as the game packs them: whether anything has to be read again.
fn print_of(bytes: &[u8]) -> u64 {
    let mix = |all: u64, piece: u64| (all ^ piece).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29);
    let pieces = bytes.chunks_exact(8);
    let rest = pieces.remainder();
    let all = pieces.fold(bytes.len() as u64, |all, p| mix(all, p.iter().rev().fold(0, |n, b| n << 8 | u64::from(*b))));
    rest.iter().fold(all, |all, b| mix(all, u64::from(*b)))
}

#[derive(Debug)]
struct Running {
    tell: Sender<Say>,
    thread: JoinHandle<bool>,
    ground: Ground,
    kept: Kept,
    /// Where the film's thread keeps the world: what each section looked like, packed.
    prints: HashMap<Spot, u64>,
    glances: Glances,
    rounds: usize,
    players: HashMap<i32, Seen>,
    names: HashMap<Vec<u8>, i32>,
    /// What everything else here is, by the entities' numbers; `None`: nothing for a film. And in which round it was seen last.
    things: HashMap<i32, (Option<Thing>, u32)>,
    round: u32,
    /// How far this round is in the game's list, and how many it has found nearby.
    next_thing: i32,
    shown: usize,
    signs: HashMap<[i32; 3], [Vec<u8>; 4]>,
    board: Board,
    listed: Listed,
    next: usize,
    ticks: u32,
    took: Duration,
    longest: Duration,
}

/// The list of players as the film has it, and how far this round through it is.
#[derive(Debug, Default)]
struct Listed {
    /// Everybody who was ever in it, by their UUID: the number that they have in the film.
    rows: HashMap<Vec<u8>, (u32, Row)>,
    told: (Vec<u8>, Vec<u8>, Vec<u32>),
    round: (Vec<u8>, Vec<u8>, i32),
    next: i32,
    found: Vec<(Vec<u8>, u32)>,
}

impl Listed {
    /// Somebody of this round: whether they are another one than before.
    fn has(&mut self, row: Row, order: Vec<u8>) -> Option<Say> {
        let next = self.rows.len();
        let known = self.rows.get(&row.uuid);
        if known.is_none() && next >= MOST_ROWS {
            return None;
        }
        let n = known.map_or(next as u32, |k| k.0);
        self.found.push((order, n));
        if known.is_some_and(|k| k.1 == row) {
            return None;
        }
        self.rows.insert(row.uuid.clone(), (n, row.clone()));
        Some(Say::Row(n, row))
    }

    /// The round is over: the list, where it is another one.
    fn ends(&mut self) -> Option<Say> {
        self.next = 0;
        self.found.sort_by(|a, b| a.0.cmp(&b.0));
        self.found.truncate(MOST_LISTED);
        let (header, footer, _) = std::mem::take(&mut self.round);
        let now = (header, footer, self.found.drain(..).map(|f| f.1).collect());
        if self.told == now {
            return None;
        }
        self.told = now;
        let (header, footer, rows) = self.told.clone();
        Some(Say::Tab(header, footer, rows))
    }
}

#[derive(Debug, Default)]
pub struct FilmRecorder {
    eyes: Option<Box<dyn Eyes>>,
    now: Option<Running>,
    open: Open,
    /// Those that have been told to end, and may still write.
    ending: Vec<JoinHandle<bool>>,
}

/// What became of a tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Went {
    On,
    /// The film is full: another one can go on.
    Full,
    /// It could not be written.
    Failed,
}

/// Waits for a thread that writes to the disk, up to three seconds.
pub fn wait_for<T>(thread: JoinHandle<T>) {
    let began = Instant::now();
    while !thread.is_finished() && began.elapsed() < Duration::from_secs(3) {
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The sections around somebody's feet, in which they may place or break a block.
fn near(p: &PlayerFrame, ground: &Ground) -> Vec<Spot> {
    let mut all: Vec<Spot> = Vec::with_capacity(4);
    for (dx, dz) in [(-2.0, -2.0), (2.0, -2.0), (-2.0, 2.0), (2.0, 2.0)] {
        for dy in [-1.5, 2.5] {
            let part = |v: f64| (v / 16.0).floor() as i32;
            let y = part(p.pos[1] + dy) - ground.low;
            let spot = (part(p.pos[0] + dx), part(p.pos[2] + dz), y as u8);
            if (0..ground.high).contains(&y) && !all.contains(&spot) {
                all.push(spot);
            }
        }
    }
    all
}

fn differences(before: &Section, now: &Section) -> Vec<(u16, u16)> {
    before.iter().zip(now).enumerate().filter(|(_, (a, b))| a != b).map(|(i, (_, b))| (i as u16, *b)).collect()
}

fn look_of(p: &PlayerFrame, also: u8, items: [Item; 6]) -> Look {
    let is = |yes: bool, flag: u8| if yes { flag } else { 0 };
    let flags = is(p.sneaking, film::SNEAKS)
        | is(p.sprinting, film::SPRINTS)
        | is(p.using_item || p.blocking, film::USES)
        | is(p.invisible, film::INVISIBLE)
        | is(p.burning, film::BURNS)
        | also;
    Look { flags, items }
}

/// Whether an arm began to swing: it did not before, or it began anew. `seen`: how far it was, if it was moving.
fn swings(seen: Option<i32>, p: &PlayerFrame) -> bool {
    p.swing_in_progress && seen.is_none_or(|was| p.swing_progress < was)
}

impl FilmRecorder {
    pub fn active(&self) -> bool {
        self.now.is_some()
    }

    pub fn open(&self) -> &Open {
        &self.open
    }

    /// Begins a film of the world that the player is in. `Err`: why not.
    pub fn begin(&mut self, env: &dyn Jni, mc: Obj, mut order: Order) -> Result<(), String> {
        let eyes = self.eyes.get_or_insert_with(|| {
            if names::is_modern() { Box::new(modern::film::Modern::find(env)) } else { Box::new(old::Old::find(env)) }
        });
        if let Some(name) = eyes.missing() {
            return Err(format!("the game has no {name}"));
        }
        let world = eyes.world(env, mc);
        if jni_failed(env) || world.is_null() {
            return Err("the player is in no world".into());
        }
        let ground = eyes.ground(env, world);
        env.delete_local_ref(world);
        (order.head.low, order.head.dimension) = (ground.low, ground.dimension.clone());
        let (tell, said) = channel();
        let open = self.open.clone();
        let thread = std::thread::Builder::new().name("vigil-film-writer".into()).spawn(move || {
            let done = film(order, &said, &open);
            let line = match &done {
                Ok(about) => format!("recorded: {about}"),
                Err(why) => format!("a film could not be written to its end: {why}"),
            };
            log::write(b"film", line.as_bytes());
            done.is_ok()
        });
        self.now = Some(Running {
            tell,
            thread: thread.map_err(|e| e.to_string())?,
            ground,
            kept: Kept::default(),
            prints: HashMap::new(),
            glances: Glances::default(),
            rounds: 0,
            players: HashMap::new(),
            names: HashMap::new(),
            things: HashMap::new(),
            round: 0,
            next_thing: 0,
            shown: 0,
            signs: HashMap::new(),
            board: Board::default(),
            listed: Listed::default(),
            next: 0,
            ticks: 0,
            took: Duration::ZERO,
            longest: Duration::ZERO,
        });
        Ok(())
    }

    /// Ends the film; its thread writes the rest. What reading it took. `env`: none when the game closes.
    pub fn end(&mut self, env: Option<&dyn Jni>) -> Option<String> {
        let r = self.now.take()?;
        if let (Some(eyes), Some(env)) = (&mut self.eyes, env) {
            eyes.release(env);
        }
        self.ending.retain(|t| !t.is_finished());
        self.ending.push(r.thread);
        let each = r.took.as_secs_f64() * 1e6 / f64::from(r.ticks.max(1));
        let most = r.longest.as_secs_f64() * 1e3;
        Some(format!("{} ticks; reading took {each:.0} \u{b5}s a tick, {most:.1} ms at most", r.ticks))
    }

    /// Waits until everything is written, but not long: the game closes, and a film without its end can be watched too.
    /// (Nothing of Java is asked any more.)
    pub fn finish(&mut self) {
        self.end(None);
        self.ending.drain(..).for_each(wait_for);
    }

    /// What the checks saw: the first line says what the others are.
    pub fn line(&self, line: Vec<u8>) {
        if let Some(r) = &self.now {
            r.say(Say::Line(line));
        }
    }

    /// Evidence against this player.
    pub fn mark(&mut self, name: &[u8], what: &[u8]) {
        if let Some(r) = &self.now
            && let Some(id) = r.names.get(name)
        {
            let _ = r.tell.send(Say::Mark(*id, what.to_vec()));
        }
    }

    /// The film goes on with this tick. `chat`: with what was said in it.
    pub fn tick(&mut self, env: &dyn Jni, mc: Obj, frame: &WorldFrame, chat: bool) -> Went {
        let (Some(eyes), Some(r)) = (&mut self.eyes, &mut self.now) else { return Went::Failed };
        let eyes = &mut **eyes;
        let began = Instant::now();
        let ticks = 1 + u32::try_from(frame.skipped_ticks).unwrap_or(0);
        r.ticks += ticks;
        if r.thread.is_finished() || r.tell.send(Say::Tick(ticks)).is_err() {
            let Some(r) = self.now.take() else { return Went::Failed };
            return if r.thread.join().unwrap_or(false) { Went::Full } else { Went::Failed };
        }
        if chat {
            frame.chat.iter().for_each(|line| r.say(Say::Said(line.clone())));
        }
        if env.push_local_frame(32) != 0 {
            jni_failed(env);
            return Went::On;
        }
        let world = eyes.world(env, mc);
        if !jni_failed(env) && !world.is_null() {
            r.follow_players(env, eyes, world, frame);
            if r.ticks % THINGS_EVERY < ticks {
                r.follow_things(env, eyes, world, frame);
            }
            r.follow_signs(env, eyes, world, frame);
            if r.ticks % BOARD_EVERY < ticks {
                r.follow_board(env, eyes, mc);
            }
            r.follow_list(env, eyes, mc);
            r.follow_blocks(env, eyes, world, frame);
        }
        jni_failed(env);
        env.pop_local_frame(Obj::NULL);
        let took = began.elapsed();
        r.took += took;
        r.longest = r.longest.max(took);
        Went::On
    }
}

impl Running {
    fn say(&self, say: Say) {
        // (Whether the other thread is still there, `tick` asks.)
        let _ = self.tell.send(say);
    }

    fn follow_players(&mut self, env: &dyn Jni, eyes: &dyn Eyes, world: Obj, frame: &WorldFrame) {
        let list = eyes.players(env, world);
        let count = if list.is_null() { 0 } else { eyes.count(env, list) };
        if jni_failed(env) {
            return;
        }
        for i in 0..count.min(256) {
            if env.push_local_frame(32) != 0 {
                jni_failed(env);
                return;
            }
            let e = eyes.at(env, list, i);
            if !jni_failed(env) && !e.is_null() {
                let id = eyes.id(env, e);
                if let Some(p) = frame.players.iter().find(|p| p.entity_id == id) {
                    self.follow(env, eyes, e, p);
                }
            }
            jni_failed(env);
            env.pop_local_frame(Obj::NULL);
        }
        let gone: Vec<i32> =
            self.players.keys().copied().filter(|id| !frame.players.iter().any(|p| p.entity_id == *id)).collect();
        for id in gone {
            self.players.remove(&id);
            self.say(Say::Goes(id));
        }
    }

    fn follow(&mut self, env: &dyn Jni, eyes: &dyn Eyes, e: Obj, p: &PlayerFrame) {
        let id = p.entity_id;
        let place = Place::new(p.pos, p.yaw, p.pitch);
        let new = !self.players.contains_key(&id);
        let seen = self.players.entry(id).or_default();
        let worn = new || (self.ticks as i32).wrapping_add(id) % WORN_EVERY == 0;
        for slot in 0..if worn { eyes.slots() } else { 1 } {
            seen.items[slot] = eyes.item(env, e, slot);
        }
        let look = look_of(p, eyes.also(env, e), seen.items);
        let (swing, hurt) = (!new && swings(seen.swing, p), !new && p.hurt_time > seen.hurt);
        seen.swing = p.swing_in_progress.then_some(p.swing_progress);
        seen.hurt = p.hurt_time;
        if new {
            let who =
                Who { id, uuid: p.uuid.clone(), name: p.name.clone(), local: p.is_local, skin: eyes.skin(env, e) };
            self.names.insert(p.name.clone(), id);
            self.say(Say::Comes(who, place, look));
        } else {
            self.say(Say::Is(id, place, look));
        }
        if swing {
            self.say(Say::Swings(id));
        }
        if hurt {
            self.say(Say::Hurt(id));
        }
    }

    fn follow_blocks(&mut self, env: &dyn Jni, eyes: &mut dyn Eyes, world: Obj, frame: &WorldFrame) {
        let Some(here) = column_of_the_viewer(frame) else { return };
        let (cx, cz) = here;
        if self.ticks % 100 == 0 {
            self.kept.forget(here);
            self.prints.retain(|s, _| is_near(s, here));
            self.glances.seen.retain(|s, _| is_near(s, here));
            self.say(Say::Near(cx, cz));
        }
        // Whoever builds or digs moves their arm: there a block is to come in time.
        let mut soon: Vec<Spot> = Vec::new();
        for p in frame.players.iter().filter(|p| p.swing_in_progress || p.using_item) {
            let there = |s: &Spot| (s.0 - cx).abs() <= AROUND && (s.1 - cz).abs() <= AROUND;
            if soon.len() < 32 {
                soon.extend(near(p, &self.ground).into_iter().filter(there));
            }
        }
        soon.sort_unstable();
        soon.dedup();
        for of in soon.chunk_by(|a, b| (a.0, a.1) == (b.0, b.1)) {
            let which = of.iter().fold(0u64, |all, s| all | 1 << s.2);
            self.follow_column(env, eyes, world, (of[0].0, of[0].1), which);
        }
        let which = self.ground.near(frame.players.iter().find(|p| p.is_local).map_or(0.0, |p| p.pos[1]));
        let side = (AROUND * 2 + 1) as usize;
        let began = Instant::now();
        for _ in 0..COLUMNS_A_TICK {
            let (x, z) = ((self.next % side) as i32 - AROUND, (self.next / side) as i32 - AROUND);
            self.next = (self.next + 1) % (side * side);
            self.glances.all = self.rounds % WHOLE_ROUND == 0;
            self.follow_column(env, eyes, world, (cx + x, cz + z), which);
            self.glances.all = false;
            self.rounds += usize::from(self.next == 0);
            if began.elapsed() > BUDGET {
                break;
            }
        }
    }

    /// What lies or flies about, and mobs.
    fn follow_things(&mut self, env: &dyn Jni, eyes: &mut dyn Eyes, world: Obj, frame: &WorldFrame) {
        let Some(me) = frame.players.iter().find(|p| p.is_local).map(|p| p.pos) else { return };
        let whole = self.next_thing == 0;
        let count = eyes.things(env, world, whole);
        if jni_failed(env) {
            return;
        }
        let began = Instant::now();
        let mut read = 0;
        while self.next_thing < count {
            // (At least some, however slow this computer is.)
            if read >= 16 && read % 8 == 0 && began.elapsed() > THINGS_BUDGET {
                return;
            }
            let i = self.next_thing;
            self.next_thing += 1;
            read += 1;
            let e = eyes.thing(env, i);
            if jni_failed(env) || e.is_null() {
                continue;
            }
            let id = eyes.id(env, e);
            let known = self.things.get(&id).copied();
            let thing = match known {
                Some((thing, _)) => thing,
                None => eyes.what(env, e),
            };
            if let Some(thing) = thing
                && self.shown < MOST_THINGS
                && let Some((pos, yaw)) = eyes.stands(env, e)
                && (0..3).all(|k| (pos[k] - me[k]).abs() < THINGS_NEAR)
            {
                self.shown += 1;
                self.say(Say::Thing(id, thing, Place::new(pos, yaw, 0.0)));
            }
            self.things.insert(id, (thing, self.round));
            jni_failed(env);
            env.delete_local_ref(e);
        }
        // (The list changes between two ticks, and one can slip past a round that took several.)
        let since = if whole { self.round } else { self.round.saturating_sub(1) };
        let gone: Vec<i32> = self.things.iter().filter(|(_, t)| t.1 < since).map(|(id, _)| *id).collect();
        (self.round, self.next_thing, self.shown) = (self.round + 1, 0, 0);
        for id in gone {
            if let Some((Some(_), _)) = self.things.remove(&id) {
                self.say(Say::ThingGoes(id));
            }
        }
    }

    /// Some of the signs, the others with the next ticks.
    fn follow_signs(&mut self, env: &dyn Jni, eyes: &mut dyn Eyes, world: Obj, frame: &WorldFrame) {
        let Some(here) = column_of_the_viewer(frame) else { return };
        let began = Instant::now();
        for _ in 0..SIGNS_A_TICK {
            if began.elapsed() > SIGNS_BUDGET || env.push_local_frame(16) != 0 {
                break;
            }
            let step = eyes.next_sign(env, world, here);
            jni_failed(env);
            env.pop_local_frame(Obj::NULL);
            match step {
                Step::Sign(at, lines) if self.signs.get(&at) != Some(&lines) => {
                    self.signs.insert(at, lines.clone());
                    // (First the sign itself: its part of the world may not have had its turn yet.)
                    let y = (at[1] >> 4) - self.ground.low;
                    if let Some(which) = u32::try_from(y).ok().and_then(|y| 1u64.checked_shl(y)) {
                        self.follow_column(env, eyes, world, (at[0] >> 4, at[2] >> 4), which);
                    }
                    self.say(Say::Sign(at, lines));
                }
                Step::Sign(..) | Step::Other => {}
                Step::Nothing => break,
            }
        }
        jni_failed(env);
    }

    fn follow_board(&mut self, env: &dyn Jni, eyes: &mut dyn Eyes, mc: Obj) {
        if env.push_local_frame(32) != 0 {
            jni_failed(env);
            return;
        }
        if let Some(board) = eyes.board(env, mc)
            && board != self.board
        {
            self.board = board.clone();
            self.say(Say::Board(board));
        }
        jni_failed(env);
        env.pop_local_frame(Obj::NULL);
    }

    /// Some of the list of players, the others with the next ticks.
    fn follow_list(&mut self, env: &dyn Jni, eyes: &mut dyn Eyes, mc: Obj) {
        if env.push_local_frame(32) != 0 {
            jni_failed(env);
            return;
        }
        if self.listed.next == 0 {
            self.listed.found.clear();
            self.listed.round =
                eyes.list(env, mc).map_or_else(Default::default, |l| (l.header, l.footer, l.count.min(256)));
            jni_failed(env);
        }
        let count = self.listed.round.2;
        for i in self.listed.next..count.min(self.listed.next + ROWS_A_TICK) {
            if env.push_local_frame(24) != 0 {
                break;
            }
            if let Some((row, order)) = eyes.row(env, i)
                && let Some(say) = self.listed.has(row, order)
            {
                self.say(say);
            }
            jni_failed(env);
            env.pop_local_frame(Obj::NULL);
        }
        jni_failed(env);
        env.pop_local_frame(Obj::NULL);
        self.listed.next += ROWS_A_TICK;
        // (Nobody: the game is between two worlds, or could not say.)
        if count == 0 {
            self.listed.next = 0;
        } else if self.listed.next >= count
            && let Some(say) = self.listed.ends()
        {
            self.say(say);
        }
    }

    /// Reads these sections of a column.
    fn follow_column(&mut self, env: &dyn Jni, eyes: &mut dyn Eyes, world: Obj, at: (i32, i32), which: u64) {
        if env.push_local_frame(40) != 0 {
            jni_failed(env);
            return;
        }
        let which = which & 1u64.checked_shl(self.ground.high as u32).map_or(u64::MAX, |bit| bit - 1);
        let (kept, prints, tell) = (&mut self.kept, &mut self.prints, &self.tell);
        eyes.column(env, world, at, which, &mut self.glances, &mut |y, part| {
            let spot = (at.0, at.1, y);
            let say = match part {
                Part::Blocks(now) => match kept.follow(spot, now) {
                    Some(New::Section(blocks)) => Say::Section(spot, blocks),
                    Some(New::Changes(blocks)) => Say::Changes(spot, blocks),
                    None => return,
                },
                Part::Packed(bytes) => {
                    let print = print_of(bytes);
                    if prints.insert(spot, print) == Some(print) {
                        return;
                    }
                    Say::Packed(spot, bytes.to_vec())
                }
            };
            let _ = tell.send(say);
        });
        jni_failed(env);
        env.pop_local_frame(Obj::NULL);
    }
}

fn column_of_the_viewer(frame: &WorldFrame) -> Option<(i32, i32)> {
    let me = frame.players.iter().find(|p| p.is_local)?;
    Some(((me.pos[0] / 16.0).floor() as i32, (me.pos[2] / 16.0).floor() as i32))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only what is new is written, in the game's order, also where the game sorts by something else than the film knows.
    #[test]
    fn the_list_of_players() {
        let row = |name: &str, ping| Row { uuid: name.into(), name: name.into(), shown: name.into(), ping };
        let mut l = Listed::default();
        let mut goes = |all: &[(&str, i32, &str)]| {
            l.round = (b"over".to_vec(), Vec::new(), all.len() as i32);
            let new = all.iter().filter(|(n, ping, order)| l.has(row(n, *ping), order.as_bytes().to_vec()).is_some());
            let new = new.count();
            let order = match l.ends() {
                Some(Say::Tab(_, _, rows)) => Some(rows),
                _ => None,
            };
            (new, order)
        };
        assert_eq!(goes(&[("a", 1, "red"), ("b", 1, "blue"), ("c", 1, "blue")]), (3, Some(vec![1, 2, 0])));
        assert_eq!(goes(&[("a", 1, "red"), ("b", 1, "blue"), ("c", 1, "blue")]), (0, None));
        assert_eq!(goes(&[("a", 7, "red"), ("c", 1, "blue")]), (1, Some(vec![2, 0])));
        assert_eq!(goes(&[("d", 7, ""), ("a", 7, ""), ("c", 1, "")]), (1, Some(vec![3, 0, 2])));
    }

    #[test]
    fn an_emoji_is_one_character() {
        let java = b"\xED\xA0\xBD\xED\xB7\xA1 Gold \xED\x95\x9C \xED\xA0\xBD".to_vec();
        assert_eq!(
            whole(java),
            [" Gold \u{d55c} ".as_bytes(), b"\xED\xA0\xBD"]
                .map(<[u8]>::to_vec)
                .iter()
                .fold("\u{1F5E1}".as_bytes().to_vec(), |all, p| [&all[..], p].concat())
        );
        assert_eq!(whole("Shop \u{b7}".into()), "Shop \u{b7}".as_bytes());
    }

    #[test]
    fn deep_worlds_are_read_from_a_little_below_the_viewer() {
        let ground = |low, high| Ground { low, high, dimension: Vec::new() };
        assert_eq!(ground(0, 16).near(200.0), u64::MAX);
        assert_eq!(ground(-4, 24).near(64.0), u64::MAX << 4);
        assert_eq!((ground(-4, 24).near(-60.0), ground(-4, 24).near(9e9)), (u64::MAX, 1 << 63));
    }

    #[test]
    fn an_arm_swings_once() {
        let p = |on: bool, at: i32| PlayerFrame { swing_in_progress: on, swing_progress: at, ..PlayerFrame::default() };
        assert!(swings(None, &p(true, 0)));
        assert!(!swings(Some(0), &p(true, 1)) && !swings(Some(5), &p(false, 0)));
        assert!(swings(Some(3), &p(true, 0)), "a new one before the last has ended");
    }

    #[test]
    fn where_somebody_can_build() {
        let p = |x: f64, y: f64| PlayerFrame { pos: [x, y, 8.0], ..PlayerFrame::default() };
        let old = Ground { low: 0, high: 16, dimension: Vec::new() };
        assert_eq!(near(&p(8.0, 72.0), &old), [(0, 0, 4)]);
        assert_eq!(near(&p(15.0, 64.0), &old), [(0, 0, 3), (0, 0, 4), (1, 0, 3), (1, 0, 4)]);
        assert!(near(&p(8.0, -40.0), &old).is_empty());
        let deep = Ground { low: -4, high: 24, ..old };
        assert_eq!(near(&p(8.0, -40.0), &deep), [(0, 0, 1)]);
    }

    /// What is built in a part of the world that was empty: in the film it is there from then on, not before.
    #[test]
    fn a_new_part_of_the_world() {
        let mut before = [0; 4096];
        before[7] = 16;
        let mut now = before;
        now[9] = 32;
        assert_eq!(differences(&before, &now), [(9, 32)]);
        let mut kept = Kept::default();
        assert!(kept.follow((0, 0, 1), &[0; 4096]).is_none(), "air");
        assert!(matches!(kept.follow((0, 0, 1), &before), Some(New::Changes(c)) if c == [(7, 16)]));
        assert!(matches!(kept.follow((0, 0, 1), &now), Some(New::Changes(c)) if c == [(9, 32)]));
        assert!(kept.follow((0, 0, 1), &now).is_none());
        kept.forget((90, 0));
        assert!(matches!(kept.follow((0, 0, 1), &[0; 4096]), Some(New::Section(_))), "seen again");
    }

    /// A glance spares reading what is as it was; every so often everything is read all the same.
    #[test]
    fn a_glance_is_enough_for_what_did_not_change() {
        let mut g = Glances::default();
        let spot = (1, 2, 3);
        assert!(g.is_new(spot, Some(7)), "never seen");
        assert!(!g.is_new(spot, Some(7)));
        assert!(g.is_new((1, 2, 4), Some(7)), "another one");
        assert!(g.is_new(spot, Some(8)) && !g.is_new(spot, Some(8)));
        assert!(g.is_new(spot, None) && g.is_new(spot, None), "a version that has no glance reads it each time");
        assert!(g.is_new(spot, Some(8)), "nobody knows what it was in between");
        g.all = true;
        assert!(g.is_new(spot, Some(8)));
    }

    #[test]
    fn another_block_is_another_print() {
        let (a, mut b) = (vec![5u8; 4099], vec![5u8; 4099]);
        assert_eq!(print_of(&a), print_of(&b));
        for i in [0, 9, 4095, 4098] {
            b[i] ^= 1;
            assert_ne!(print_of(&a), print_of(&b), "{i}");
            b[i] ^= 1;
        }
    }
}
