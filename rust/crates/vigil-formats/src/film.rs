//! A whole match: the blocks of the world, and everybody who was seen in it, tick by tick. `vigil-runtime` records it, and plays it in the game
//! again from a server on this computer.
//!
//! After [`MAGIC`] come blocks of records, each with its packed and its full length (u32, little endian) before it, deflated by itself: what a
//! crash left behind can be read up to the last whole block. A record is a byte that says what it is, and numbers of seven bits a byte.
//! A section of the world (16 blocks in each direction) is written once, as it was when it was seen first; after that only its changes are.
//! What the checks saw of the match ([`crate::trace`]) is in blocks of its own, which begin with [`CHECKS`]: lines of text that have their own time.

use crate::share::Cleaner;
use crate::zip::{deflated, inflated};
use std::collections::BTreeMap;
use std::io::{self, Write};
use std::sync::Arc;

pub const MAGIC: &[u8; 8] = b"VFILM 1\n";
/// So much is gathered before it is packed (bytes).
const PIECE: usize = 256 << 10;
/// More than this is no film: 6 hours, a section of every column in sight, and so many players.
const MOST_TICKS: u32 = 6 * 60 * 60 * 20;
const MOST_SECTIONS: usize = 40_000;
const MOST_ACTORS: usize = 4096;
const MOST_FULL: usize = PIECE * 8;

const HEAD: u8 = 0;
const TICKS: u8 = 1;
const SECTION: u8 = 2;
const CHANGES: u8 = 3;
const COMES: u8 = 4;
const GOES: u8 = 5;
const MOVES: u8 = 6;
const LOOKS: u8 = 7;
const SWINGS: u8 = 8;
const HURT: u8 = 9;
const MARK: u8 = 10;
const THING: u8 = 11;
const THING_MOVES: u8 = 12;
const THING_GOES: u8 = 13;
const SAID: u8 = 14;
const SIGN: u8 = 15;
/// As [`LOOKS`], and with something in the other hand.
const LOOKS_BOTH: u8 = 16;
const BOARD: u8 = 17;
const ROW: u8 = 18;
const TAB: u8 = 19;
/// The first byte of a block of lines, up to the block's end.
const CHECKS: u8 = 20;
/// What was gathered is written after so many ticks, however little it is: a game can crash.
const LATEST: u32 = 400;
const MOST_THINGS: usize = 100_000;
/// How many were ever in the list of players, how many are at once, and how often it changes.
pub const MOST_ROWS: usize = 4096;
const MOST_LISTED: u64 = 256;
const MOST_TABS: usize = 100_000;
const MOST_LINES: u64 = 64;

/// What is true of a player ([`Look::flags`]).
pub const SNEAKS: u8 = 1;
pub const SPRINTS: u8 = 2;
pub const USES: u8 = 4;
pub const INVISIBLE: u8 = 8;
pub const BURNS: u8 = 16;
pub const GLIDES: u8 = 32;
pub const SWIMS: u8 = 64;

/// The number of a section: the column's, and which one from below ([`Head::low`]).
pub type Spot = (i32, i32, u8);
/// More sections on each other than any world has.
const HIGHEST: u8 = 128;
/// The blocks of a section as the game numbers them, y first, then z, then x.
pub type Section = [u16; 4096];

/// In thousandths of a block and hundredths of a degree.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Place {
    pub at: [i32; 3],
    pub yaw: i32,
    pub pitch: i32,
}

impl Place {
    pub fn new(at: [f64; 3], yaw: f32, pitch: f32) -> Place {
        let whole = |v: f64| v.round().clamp(-1e9, 1e9) as i32;
        // (A game adds up every turn: only where it leads matters.)
        let yaw = f64::from(yaw).rem_euclid(360.0);
        Place {
            at: at.map(|v| whole(v * 1000.0)),
            yaw: whole(yaw * 100.0),
            pitch: whole(f64::from(pitch).clamp(-90.0, 90.0) * 100.0),
        }
    }

    pub fn pos(&self) -> [f64; 3] {
        self.at.map(|v| f64::from(v) / 1000.0)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub flags: u8,
    /// In the hand, on the feet, the legs, the chest and the head, and in the other hand.
    pub items: [Item; 6],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Item {
    /// None below 1.
    pub id: i32,
    /// The kind of it, as wool has; or how worn it is.
    pub data: i32,
    /// Of leather that was dyed.
    pub color: Option<u32>,
    /// It is enchanted.
    pub shines: bool,
}

/// Who somebody is. `skin`: Mojang's signed text about it, and the signature.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Who {
    pub id: i32,
    pub uuid: Vec<u8>,
    pub name: Vec<u8>,
    pub local: bool,
    pub skin: Option<(Vec<u8>, Vec<u8>)>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Head {
    /// The game's version, such as "1.8.9".
    pub game: Vec<u8>,
    pub server: Vec<u8>,
    pub mode: Vec<u8>,
    pub started_epoch_ms: u64,
    /// Which section of a column is the lowest: below 0 where the world goes deeper than that.
    pub low: i32,
    /// Which of the game's worlds it is, such as "minecraft:the_nether"; empty: the usual one.
    pub dimension: Vec<u8>,
}

// ── Writing ────────────────────────────────────────────────────────────────────────────────────

fn number(out: &mut Vec<u8>, mut n: u64) {
    while n > 127 {
        out.push(n as u8 | 128);
        n >>= 7;
    }
    out.push(n as u8);
}

/// Small numbers of either sign become small ones.
fn signed(out: &mut Vec<u8>, n: i64) {
    number(out, (n << 1 ^ n >> 63) as u64);
}

fn text(out: &mut Vec<u8>, t: &[u8]) {
    number(out, t.len() as u64);
    out.extend(t);
}

/// Something that is no player: what lies on the ground or flies about, and mobs. `kind` is the number that the game has for it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Thing {
    pub kind: u8,
    /// Which item lies there.
    pub item: Item,
}

/// What stands at the side of the screen; without a title and lines there is nothing.
///
/// The texts here, in [`Row`] and in [`Tab`] are as the version itself writes them: in 1.8.9 with \u{a7} codes, later in the NBT of the network.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Board {
    pub title: Vec<u8>,
    /// From above: each line, and what is at its right end.
    pub lines: Vec<(Vec<u8>, Vec<u8>)>,
}

/// Somebody in the list of players.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    pub uuid: Vec<u8>,
    pub name: Vec<u8>,
    /// What the list shows as their name.
    pub shown: Vec<u8>,
    /// In milliseconds.
    pub ping: i32,
}

/// The list of players: what is over and under it, and who is in it, in its order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tab {
    pub header: Vec<u8>,
    pub footer: Vec<u8>,
    pub rows: Vec<Arc<Row>>,
}

fn put_item(out: &mut Vec<u8>, item: &Item) {
    signed(out, i64::from(item.id));
    if item.id > 0 {
        signed(out, i64::from(item.data));
        number(out, item.color.map_or(0, |c| u64::from(c & 0xFF_FFFF) + 1) << 1 | u64::from(item.shines));
    }
}

fn put_head(piece: &mut Vec<u8>, head: &Head) {
    piece.push(HEAD);
    for t in [&head.game, &head.server, &head.mode] {
        text(piece, t);
    }
    number(piece, head.started_epoch_ms);
    if head.low != 0 || !head.dimension.is_empty() {
        signed(piece, i64::from(head.low));
        text(piece, &head.dimension);
    }
}

/// A block of the file. How long it is there.
fn put_piece(out: &mut impl Write, full: &[u8]) -> io::Result<u64> {
    let packed = deflated(full);
    out.write_all(&(packed.len() as u32).to_le_bytes())?;
    out.write_all(&(full.len() as u32).to_le_bytes())?;
    out.write_all(&packed)?;
    Ok(8 + packed.len() as u64)
}

/// Writes a film; what it knows of each player is what it wrote of them last.
#[derive(Debug)]
pub struct Writer<W: Write> {
    out: W,
    piece: Vec<u8>,
    written: u64,
    /// Ticks that are not written yet.
    waiting: u32,
    ticks: u32,
    packed_at: u32,
    actors: BTreeMap<i32, (Place, Look)>,
    things: BTreeMap<i32, Place>,
    lines: Vec<u8>,
}

impl<W: Write> Writer<W> {
    pub fn new(mut out: W, head: &Head) -> io::Result<Writer<W>> {
        out.write_all(MAGIC)?;
        let mut piece = Vec::new();
        put_head(&mut piece, head);
        let written = MAGIC.len() as u64;
        let mut w = Writer {
            out,
            piece,
            written,
            waiting: 0,
            ticks: 0,
            packed_at: 0,
            actors: BTreeMap::new(),
            things: BTreeMap::new(),
            lines: Vec::new(),
        };
        // (By itself, so that a list of films reads little of each.)
        w.pack()?;
        Ok(w)
    }

    /// In the file so far.
    pub fn bytes(&self) -> u64 {
        self.written
    }
    pub fn ticks(&self) -> u32 {
        self.ticks
    }

    /// So many ticks later. What follows belongs to that tick.
    pub fn tick(&mut self, n: u32) -> io::Result<()> {
        self.waiting += n;
        self.ticks += n;
        if self.piece.len() < PIECE && self.ticks - self.packed_at < LATEST {
            return Ok(());
        }
        self.write_waiting();
        self.pack()
    }

    fn write_waiting(&mut self) {
        if self.waiting > 0 {
            self.piece.push(TICKS);
            number(&mut self.piece, u64::from(self.waiting));
            self.waiting = 0;
        }
    }

    fn begin(&mut self, kind: u8) -> &mut Vec<u8> {
        self.write_waiting();
        self.piece.push(kind);
        &mut self.piece
    }

    /// The first time that this section is seen.
    pub fn section(&mut self, (x, z, y): Spot, blocks: &Section) -> io::Result<()> {
        // (Many can come in one tick, and a piece that is too long is not read again.)
        if self.piece.len() >= PIECE {
            self.pack()?;
        }
        let out = self.begin(SECTION);
        signed(out, i64::from(x));
        signed(out, i64::from(z));
        out.push(y);
        out.extend(blocks.iter().flat_map(|b| b.to_le_bytes()));
        Ok(())
    }

    /// Blocks that are others now: their number in the section, and what they are.
    pub fn changes(&mut self, (x, z, y): Spot, blocks: &[(u16, u16)]) {
        let out = self.begin(CHANGES);
        signed(out, i64::from(x));
        signed(out, i64::from(z));
        out.push(y);
        number(out, blocks.len() as u64);
        for &(at, block) in blocks {
            number(out, u64::from(at));
            number(out, u64::from(block));
        }
    }

    pub fn comes(&mut self, who: &Who, place: Place, look: Look) {
        let out = self.begin(COMES);
        signed(out, i64::from(who.id));
        text(out, &who.uuid);
        text(out, &who.name);
        out.push(u8::from(who.local) | u8::from(who.skin.is_some()) << 1);
        if let Some((value, signature)) = &who.skin {
            text(out, value);
            text(out, signature);
        }
        self.actors.insert(who.id, (Place::default(), Look::default()));
        self.is(who.id, place, look);
    }

    pub fn goes(&mut self, id: i32) {
        if self.actors.remove(&id).is_some() {
            signed(self.begin(GOES), i64::from(id));
        }
    }

    pub fn knows(&self, id: i32) -> bool {
        self.actors.contains_key(&id)
    }
    pub fn known(&self) -> Vec<i32> {
        self.actors.keys().copied().collect()
    }

    /// Where a player is now, and how they look: written where that is something new.
    pub fn is(&mut self, id: i32, place: Place, look: Look) {
        let Some(&(was, looked)) = self.actors.get(&id) else { return };
        if place != was {
            let out = self.begin(MOVES);
            signed(out, i64::from(id));
            for k in 0..3 {
                signed(out, i64::from(place.at[k]) - i64::from(was.at[k]));
            }
            signed(out, i64::from(place.yaw) - i64::from(was.yaw));
            signed(out, i64::from(place.pitch) - i64::from(was.pitch));
        }
        if look != looked {
            let both = look.items[5] != Item::default();
            let out = self.begin(if both { LOOKS_BOTH } else { LOOKS });
            signed(out, i64::from(id));
            out.push(look.flags);
            look.items.iter().take(if both { 6 } else { 5 }).for_each(|item| put_item(out, item));
        }
        self.actors.insert(id, (place, look));
    }

    pub fn swings(&mut self, id: i32) {
        signed(self.begin(SWINGS), i64::from(id));
    }
    pub fn hurt(&mut self, id: i32) {
        signed(self.begin(HURT), i64::from(id));
    }

    /// Evidence against this player.
    pub fn mark(&mut self, id: i32, what: &[u8]) {
        let out = self.begin(MARK);
        signed(out, i64::from(id));
        text(out, what);
    }

    /// Where a thing is now; the first time, what it is too.
    pub fn thing(&mut self, id: i32, thing: Thing, place: Place) {
        let was = self.things.insert(id, place);
        if was == Some(place) {
            return;
        }
        let out = self.begin(if was.is_some() { THING_MOVES } else { THING });
        signed(out, i64::from(id));
        if was.is_none() {
            out.push(thing.kind);
            put_item(out, &thing.item);
        }
        let was = was.unwrap_or_default();
        for k in 0..3 {
            signed(out, i64::from(place.at[k]) - i64::from(was.at[k]));
        }
        signed(out, i64::from(place.yaw) - i64::from(was.yaw));
    }

    pub fn thing_goes(&mut self, id: i32) {
        if self.things.remove(&id).is_some() {
            signed(self.begin(THING_GOES), i64::from(id));
        }
    }

    /// A line of the chat.
    pub fn said(&mut self, line: &[u8]) {
        text(self.begin(SAID), line);
    }

    /// What a sign says.
    pub fn sign(&mut self, at: [i32; 3], lines: &[Vec<u8>; 4]) {
        let out = self.begin(SIGN);
        at.iter().for_each(|v| signed(out, i64::from(*v)));
        lines.iter().for_each(|l| text(out, l));
    }

    pub fn board(&mut self, board: &Board) {
        let out = self.begin(BOARD);
        text(out, &board.title);
        number(out, board.lines.len() as u64);
        for (line, right) in &board.lines {
            text(out, line);
            text(out, right);
        }
    }

    /// Somebody of the list of players, by a number of their own there (below [`MOST_ROWS`]).
    pub fn row(&mut self, n: u32, row: &Row) {
        let out = self.begin(ROW);
        number(out, u64::from(n));
        for t in [&row.uuid, &row.name, &row.shown] {
            text(out, t);
        }
        signed(out, i64::from(row.ping));
    }

    /// Who is in the list of players now, by those numbers.
    pub fn tab(&mut self, header: &[u8], footer: &[u8], rows: &[u32]) {
        let out = self.begin(TAB);
        text(out, header);
        text(out, footer);
        number(out, rows.len() as u64);
        rows.iter().for_each(|n| number(out, u64::from(*n)));
    }

    /// A line of what the checks saw, without its end.
    pub fn line(&mut self, line: &[u8]) -> io::Result<()> {
        if self.lines.len() + line.len() >= MOST_FULL {
            self.pack_lines()?;
        }
        // (No line is as long; one that is could not be read again.)
        if line.len() + 2 < MOST_FULL {
            self.lines.extend(line);
            self.lines.push(b'\n');
        }
        if self.lines.len() >= PIECE { self.pack_lines() } else { Ok(()) }
    }

    fn pack_lines(&mut self) -> io::Result<()> {
        if !self.lines.is_empty() {
            let mut full = vec![CHECKS];
            full.append(&mut self.lines);
            self.written += put_piece(&mut self.out, &full)?;
        }
        Ok(())
    }

    fn pack(&mut self) -> io::Result<()> {
        // (A section can be longer than what is gathered at once; a piece never ends within a record.)
        self.packed_at = self.ticks;
        let full = std::mem::take(&mut self.piece);
        if !full.is_empty() {
            self.written += put_piece(&mut self.out, &full)?;
        }
        self.pack_lines()?;
        self.out.flush()
    }

    pub fn end(mut self) -> io::Result<W> {
        self.write_waiting();
        self.pack()?;
        Ok(self.out)
    }
}

// ── Reading ────────────────────────────────────────────────────────────────────────────────────

/// What somebody did at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Swings,
    Hurt,
}

/// A player from when they came to when they went. Each list has the tick first, and grows with it.
#[derive(Clone, Debug, Default)]
pub struct Actor {
    pub who: Who,
    pub from: u32,
    pub to: u32,
    pub places: Vec<(u32, Place)>,
    pub looks: Vec<(u32, Look)>,
    pub acts: Vec<(u32, Act)>,
}

/// The last entry that is not after `tick`.
fn latest<T>(list: &[(u32, T)], tick: u32) -> Option<usize> {
    list.partition_point(|(t, _)| *t <= tick).checked_sub(1)
}

impl Actor {
    pub fn here(&self, tick: u32) -> bool {
        (self.from..self.to).contains(&tick)
    }

    /// Where they are at this moment, which may lie between two ticks.
    pub fn place(&self, at: f64) -> Place {
        let tick = at.max(0.0) as u32;
        let Some(i) = latest(&self.places, tick) else {
            return self.places.first().map_or_else(Place::default, |p| p.1);
        };
        let now = self.places[i].1;
        let part = at - f64::from(tick);
        let Some(&(_, next)) = self.places.get(i + 1).filter(|(t, _)| *t == tick + 1 && part > 0.0) else { return now };
        // Whoever is somewhere else at once does not fly there.
        if (0..3).any(|k| (next.at[k] - now.at[k]).abs() > 8000) {
            return now;
        }
        let between = |a: i32, b: i32| a + (f64::from(b - a) * part).round() as i32;
        let turn = (next.yaw - now.yaw + 18_000).rem_euclid(36_000) - 18_000;
        Place {
            at: [0, 1, 2].map(|k| between(now.at[k], next.at[k])),
            yaw: now.yaw + (f64::from(turn) * part).round() as i32,
            pitch: between(now.pitch, next.pitch),
        }
    }

    pub fn look(&self, tick: u32) -> Look {
        latest(&self.looks, tick).map_or_else(Look::default, |i| self.looks[i].1)
    }

    /// After `from`, up to `to`.
    pub fn acts_between(&self, from: u32, to: u32) -> &[(u32, Act)] {
        let i = self.acts.partition_point(|(t, _)| *t <= from);
        let j = self.acts.partition_point(|(t, _)| *t <= to);
        &self.acts[i..j.max(i)]
    }
}

#[derive(Clone, Debug)]
pub struct Mark {
    pub tick: u32,
    /// Which of the film's actors.
    pub actor: usize,
    pub what: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct Change {
    pub tick: u32,
    pub spot: Spot,
    pub at: u16,
    pub block: u16,
}

/// A thing from when it came to when it went, and where it was.
#[derive(Clone, Debug, Default)]
pub struct ThingSeen {
    pub thing: Thing,
    pub from: u32,
    pub to: u32,
    pub places: Vec<(u32, Place)>,
}

impl ThingSeen {
    pub fn here(&self, tick: u32) -> bool {
        (self.from..self.to).contains(&tick)
    }
    pub fn place(&self, tick: u32) -> Place {
        latest(&self.places, tick).map_or_else(Place::default, |i| self.places[i].1)
    }

    /// Where it is between two ticks. Vigil does not come round to everything in every tick: a short gap is filled, and in a long one it
    /// lay still.
    pub fn place_at(&self, tick: f64) -> Place {
        const GAP: u32 = 5;
        let Some(i) = latest(&self.places, tick as u32) else { return Place::default() };
        let (from, a) = self.places[i];
        let Some((to, b)) = self.places.get(i + 1).filter(|n| n.0 - from <= GAP) else { return a };
        let part = ((tick - f64::from(from)) / f64::from(to - from)).clamp(0.0, 1.0);
        let between = |a: i32, b: i32| a + (f64::from(b - a) * part).round() as i32;
        // (The shorter way round.)
        let turn = (b.yaw - a.yaw + 18_000).rem_euclid(36_000) - 18_000;
        Place {
            at: [0, 1, 2].map(|k| between(a.at[k], b.at[k])),
            yaw: a.yaw + (f64::from(turn) * part).round() as i32,
            ..a
        }
    }
}

/// What a sign says from a tick on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sign {
    pub tick: u32,
    pub at: [i32; 3],
    pub lines: [Vec<u8>; 4],
}

#[derive(Clone, Debug, Default)]
pub struct Film {
    pub head: Head,
    pub ticks: u32,
    /// The world as each part of it was seen first.
    pub world: World,
    pub changes: Vec<Change>,
    pub actors: Vec<Actor>,
    pub marks: Vec<Mark>,
    pub things: Vec<ThingSeen>,
    pub said: Vec<(u32, Vec<u8>)>,
    pub signs: Vec<Sign>,
    pub boards: Vec<(u32, Board)>,
    pub tabs: Vec<(u32, Tab)>,
}

/// (Shared: a film and whoever watches it have the same sections until one changes.)
pub type World = BTreeMap<Spot, Arc<Section>>;

struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n)?;
        self.0 = b;
        Some(a)
    }
    fn byte(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    fn number(&mut self) -> Option<u64> {
        let mut n = 0u64;
        for shift in (0..64).step_by(7) {
            let b = self.byte()?;
            n |= u64::from(b & 127) << shift;
            if b < 128 {
                return Some(n);
            }
        }
        None
    }
    fn signed(&mut self) -> Option<i64> {
        let n = self.number()?;
        Some((n >> 1) as i64 ^ -((n & 1) as i64))
    }
    fn whole(&mut self) -> Option<i32> {
        i32::try_from(self.signed()?).ok()
    }
    fn text(&mut self) -> Option<Vec<u8>> {
        let n = usize::try_from(self.number()?).ok()?;
        Some(self.take(n)?.to_vec())
    }
    fn item(&mut self) -> Option<Item> {
        let mut item = Item { id: self.whole()?, ..Item::default() };
        if item.id > 0 {
            item.data = self.whole()?;
            let more = self.number()?;
            item.shines = more & 1 != 0;
            item.color = u32::try_from(more >> 1).ok()?.checked_sub(1);
        }
        Some(item)
    }
    fn spot(&mut self) -> Option<Spot> {
        let near = |v: i32| (-2_000_000..2_000_000).contains(&v).then_some(v);
        Some((near(self.whole()?)?, near(self.whole()?)?, self.byte().filter(|y| *y < HIGHEST)?))
    }
}

/// Reads what was written, up to where it stops making sense.
#[derive(Default)]
struct Reading {
    film: Film,
    /// Which actor each number is now.
    ids: BTreeMap<i32, usize>,
    things: BTreeMap<i32, usize>,
    /// The blocks that are others than in `film.world` by now.
    changed: BTreeMap<(Spot, u16), u16>,
    /// Who was ever in the list of players, and the list as it is.
    rows: BTreeMap<u64, Arc<Row>>,
    tab: Option<(Vec<u8>, Vec<u8>, Vec<u64>)>,
}

impl Reading {
    /// The list of players is another one now.
    fn list(&mut self) {
        let Some((header, footer, rows)) = &self.tab else { return };
        let rows = rows.iter().filter_map(|n| self.rows.get(n).cloned()).collect();
        let tab = Tab { header: header.clone(), footer: footer.clone(), rows };
        let (now, tabs) = (self.film.ticks, &mut self.film.tabs);
        let room = tabs.len() < MOST_TABS;
        match tabs.last_mut() {
            Some((at, last)) if *at == now => *last = tab,
            _ if room => tabs.push((now, tab)),
            _ => {}
        }
    }

    fn record(&mut self, b: &mut Bytes<'_>) -> Option<()> {
        let f = &mut self.film;
        let now = f.ticks;
        match b.byte()? {
            HEAD => {
                f.head = Head {
                    game: b.text()?,
                    server: b.text()?,
                    mode: b.text()?,
                    started_epoch_ms: b.number()?,
                    ..Head::default()
                };
                // (Nothing else is in the first piece.)
                if !b.0.is_empty() {
                    f.head.low = b.whole().filter(|low| (-128..=0).contains(low))?;
                    f.head.dimension = b.text()?;
                }
            }
            TICKS => {
                f.ticks = u32::try_from(b.number()?).ok()?.checked_add(now).filter(|t| *t <= MOST_TICKS)?;
            }
            SECTION => {
                let spot = b.spot()?;
                let mut s = [0u16; 4096];
                for (to, from) in s.iter_mut().zip(b.take(8192)?.chunks_exact(2)) {
                    *to = u16::from_le_bytes([from[0], from[1]]);
                }
                if f.world.len() >= MOST_SECTIONS {
                    return None;
                }
                // (Whoever comes back to where they were sees it anew.)
                match f.world.get(&spot) {
                    None => {
                        f.world.insert(spot, Arc::new(s));
                    }
                    Some(first) => {
                        for at in 0..4096u16 {
                            let was = self.changed.get(&(spot, at)).copied().unwrap_or(first[at as usize]);
                            let block = s[at as usize];
                            if was != block {
                                self.changed.insert((spot, at), block);
                                f.changes.push(Change { tick: now, spot, at, block });
                            }
                        }
                    }
                }
            }
            CHANGES => {
                let spot = b.spot()?;
                for _ in 0..b.number()?.min(4096) {
                    let at = u16::try_from(b.number()?).ok().filter(|at| *at < 4096)?;
                    let block = u16::try_from(b.number()?).ok()?;
                    self.changed.insert((spot, at), block);
                    f.changes.push(Change { tick: now, spot, at, block });
                }
            }
            COMES => {
                let id = b.whole()?;
                let (uuid, name, about) = (b.text()?, b.text()?, b.byte()?);
                let skin = if about & 2 != 0 { Some((b.text()?, b.text()?)) } else { None };
                if f.actors.len() >= MOST_ACTORS {
                    return None;
                }
                if let Some(&before) = self.ids.get(&id) {
                    f.actors[before].to = now;
                }
                self.ids.insert(id, f.actors.len());
                let who = Who { id, uuid, name, local: about & 1 != 0, skin };
                f.actors.push(Actor { who, from: now, to: u32::MAX, ..Actor::default() });
            }
            GOES => {
                let gone = self.ids.remove(&b.whole()?)?;
                f.actors[gone].to = now;
            }
            kind @ (THING | THING_MOVES) => {
                let id = b.whole()?;
                if kind == THING {
                    if f.things.len() >= MOST_THINGS {
                        return None;
                    }
                    let thing = Thing { kind: b.byte()?, item: b.item()? };
                    self.things.insert(id, f.things.len());
                    f.things.push(ThingSeen { thing, from: now, to: u32::MAX, places: Vec::new() });
                }
                let seen = &mut f.things[*self.things.get(&id)?];
                let was = seen.places.last().map_or_else(Place::default, |p| p.1);
                let mut step = |v: i32| i32::try_from(b.signed()?.checked_add(i64::from(v))?).ok();
                let at = [step(was.at[0])?, step(was.at[1])?, step(was.at[2])?];
                seen.places.push((now, Place { at, yaw: step(was.yaw)?, pitch: 0 }));
            }
            THING_GOES => {
                let gone = self.things.remove(&b.whole()?)?;
                f.things[gone].to = now;
            }
            SAID => f.said.push((now, b.text()?)),
            SIGN => {
                let at = [b.whole()?, b.whole()?, b.whole()?];
                let lines = [b.text()?, b.text()?, b.text()?, b.text()?];
                f.signs.push(Sign { tick: now, at, lines });
            }
            BOARD => {
                let mut board = Board { title: b.text()?, lines: Vec::new() };
                for _ in 0..b.number().filter(|n| *n <= MOST_LINES)? {
                    board.lines.push((b.text()?, b.text()?));
                }
                f.boards.push((now, board));
            }
            ROW => {
                let n = b.number().filter(|n| *n < MOST_ROWS as u64)?;
                let row = Row { uuid: b.text()?, name: b.text()?, shown: b.text()?, ping: b.whole()? };
                self.rows.insert(n, Arc::new(row));
                self.list();
            }
            TAB => {
                let (header, footer) = (b.text()?, b.text()?);
                let count = b.number().filter(|n| *n <= MOST_LISTED)?;
                let rows = (0..count).map(|_| b.number()).collect::<Option<_>>()?;
                self.tab = Some((header, footer, rows));
                self.list();
            }
            kind => {
                let which = *self.ids.get(&b.whole()?)?;
                let a = &mut f.actors[which];
                match kind {
                    MOVES => {
                        let was = a.places.last().map_or_else(Place::default, |p| p.1);
                        let mut step = |v: i32| i32::try_from(b.signed()?.checked_add(i64::from(v))?).ok();
                        let at = [step(was.at[0])?, step(was.at[1])?, step(was.at[2])?];
                        a.places.push((now, Place { at, yaw: step(was.yaw)?, pitch: step(was.pitch)? }));
                    }
                    LOOKS | LOOKS_BOTH => {
                        let flags = b.byte()?;
                        let mut items = [Item::default(); 6];
                        for item in items.iter_mut().take(if kind == LOOKS { 5 } else { 6 }) {
                            *item = b.item()?;
                        }
                        a.looks.push((now, Look { flags, items }));
                    }
                    SWINGS => a.acts.push((now, Act::Swings)),
                    HURT => a.acts.push((now, Act::Hurt)),
                    MARK => f.marks.push(Mark { tick: now, actor: which, what: b.text()? }),
                    _ => return None,
                }
            }
        }
        Some(())
    }
}

/// The pieces of a film, unpacked one after the other.
fn pieces(bytes: &[u8]) -> Option<impl Iterator<Item = Vec<u8>> + '_> {
    let mut rest = bytes.strip_prefix(MAGIC)?;
    Some(std::iter::from_fn(move || {
        let (sizes, after) = rest.split_at_checked(8)?;
        let size = |i: usize| u32::from_le_bytes([sizes[i], sizes[i + 1], sizes[i + 2], sizes[i + 3]]) as usize;
        let (packed, after) = after.split_at_checked(size(0))?;
        rest = after;
        inflated(packed, size(4).min(MOST_FULL)).filter(|full| full.len() == size(4))
    }))
}

/// The film, up to the last whole piece. `None`: this is none.
pub fn read(bytes: &[u8]) -> Option<Film> {
    let mut r = Reading::default();
    'all: for piece in pieces(bytes)?.filter(|p| p.first() != Some(&CHECKS)) {
        let mut b = Bytes(&piece);
        while !b.0.is_empty() {
            if r.record(&mut b).is_none() {
                break 'all;
            }
        }
    }
    let mut film = r.film;
    let end = film.ticks + 1;
    film.actors.iter_mut().for_each(|a| a.to = a.to.min(end));
    film.things.iter_mut().for_each(|a| a.to = a.to.min(end));
    (!film.head.game.is_empty()).then_some(film)
}

/// Only what the first piece begins with, for a list of films.
pub fn head(bytes: &[u8]) -> Option<Head> {
    let mut r = Reading::default();
    r.record(&mut Bytes(&pieces(bytes)?.next()?))?;
    (!r.film.head.game.is_empty()).then_some(r.film.head)
}

/// What the checks saw of the match, as a recording of its own ([`crate::trace`]); empty if they saw nothing. `None`: this is no film.
pub fn checks(bytes: &[u8]) -> Option<Vec<u8>> {
    let lines = pieces(bytes)?.filter(|p| p.first() == Some(&CHECKS));
    Some(lines.flat_map(|p| p.into_iter().skip(1)).collect())
}

/// Whether there is something in it that the checks saw.
pub fn has_checks(bytes: &[u8]) -> bool {
    pieces(bytes).is_some_and(|mut all| all.any(|p| p.first() == Some(&CHECKS)))
}

/// The same film with these lines at its end, or `None` if this is none. What a crash left half written there goes.
pub fn with_checks(bytes: &[u8], lines: &[u8]) -> Option<Vec<u8>> {
    let mut out = bytes[..whole_until(bytes)?].to_vec();
    let mut piece = vec![CHECKS];
    for line in lines.split_inclusive(|b| *b == b'\n') {
        if piece.len() > 1 && piece.len() + line.len() >= PIECE {
            put_piece(&mut out, &piece).ok()?;
            piece.truncate(1);
        }
        if line.len() + 1 >= MOST_FULL {
            return None;
        }
        piece.extend(line);
    }
    if piece.len() > 1 {
        put_piece(&mut out, &piece).ok()?;
    }
    Some(out)
}

/// Where the last whole block ends.
fn whole_until(bytes: &[u8]) -> Option<usize> {
    let mut at = bytes.strip_prefix(MAGIC).map(|_| MAGIC.len())?;
    while let Some(size) = bytes.get(at..at + 4) {
        let packed = u32::from_le_bytes([size[0], size[1], size[2], size[3]]) as usize;
        let next = at.checked_add(8)?.checked_add(packed)?;
        if next > bytes.len() {
            break;
        }
        at = next;
    }
    Some(at)
}

/// The film as it can be given away ([`crate::share`]): without the chat, signs, skins, the board and what is around the list of players, in all of
/// which a server or a player can have written anything. Names are left out too, unless `cleaner` keeps them.
pub fn shared(bytes: &[u8], cleaner: &mut Cleaner) -> Result<Vec<u8>, String> {
    let all = pieces(bytes).ok_or("no recording of Vigil")?;
    let (mut r, mut out) = (Reading::default(), MAGIC.to_vec());
    let put = |out: &mut Vec<u8>, piece: &[u8]| put_piece(out, piece).map(drop).map_err(|e| e.to_string());
    let mut first = true;
    'all: for piece in all {
        if piece.first() == Some(&CHECKS) {
            let mut clean = vec![CHECKS];
            for line in piece[1..].split(|b| *b == b'\n').filter(|l| !l.is_empty()) {
                clean.extend(cleaner.line(line)?);
                clean.push(b'\n');
            }
            put(&mut out, &clean)?;
            continue;
        }
        let (mut b, mut clean) = (Bytes(&piece), Vec::new());
        while let Some(&kind) = b.0.first() {
            let before = b.0;
            if r.record(&mut b).is_none() {
                break 'all;
            }
            let raw = &before[..before.len() - b.0.len()];
            match kind {
                HEAD => {
                    let head = &r.film.head;
                    let head = Head {
                        server: cleaner.server(&head.server),
                        started_epoch_ms: Cleaner::day(head.started_epoch_ms as f64) as u64,
                        ..head.clone()
                    };
                    put_head(&mut clean, &head);
                }
                COMES => {
                    let who = &r.film.actors.last().ok_or("nobody came")?.who;
                    let (name, uuid) = cleaner.player(&who.name, &who.uuid);
                    clean.push(COMES);
                    signed(&mut clean, i64::from(who.id));
                    text(&mut clean, &uuid);
                    text(&mut clean, &name);
                    clean.push(u8::from(who.local));
                }
                ROW => {
                    let mut b = Bytes(&raw[1..]);
                    let row = (|| Some((b.number()?, b.text()?, b.text()?, b.text()?, b.whole()?)))();
                    let (n, uuid, name, _, ping) = row.ok_or("a damaged list")?;
                    let (name, uuid) = cleaner.player(&name, &uuid);
                    clean.push(ROW);
                    number(&mut clean, n);
                    // (What the list shows as their name: none, and the name stands there.)
                    for t in [&uuid, &name, &Vec::new()] {
                        text(&mut clean, t);
                    }
                    signed(&mut clean, i64::from(ping));
                }
                TAB => {
                    let rows = r.tab.as_ref().map_or(&[][..], |t| &t.2);
                    clean.push(TAB);
                    text(&mut clean, b"");
                    text(&mut clean, b"");
                    number(&mut clean, rows.len() as u64);
                    rows.iter().for_each(|n| number(&mut clean, *n));
                }
                MARK => {
                    // (Its text can name whom they hit; which check it was is enough.)
                    let m = r.film.marks.last().ok_or("no mark")?;
                    let check = m.what.split(|b| !b.is_ascii_alphanumeric() && *b != b' ').next().unwrap_or_default();
                    clean.push(MARK);
                    signed(&mut clean, i64::from(r.film.actors[m.actor].who.id));
                    text(&mut clean, check.trim_ascii());
                }
                SAID | SIGN | BOARD => {}
                _ => clean.extend(raw),
            }
            // (The world is not needed, and there is much of it.)
            r.film.changes.clear();
            r.film.said.clear();
        }
        if first && clean.first() != Some(&HEAD) {
            return Err("no recording of Vigil".into());
        }
        first = false;
        if !clean.is_empty() {
            put(&mut out, &clean)?;
        }
    }
    if first { Err("no recording of Vigil".into()) } else { Ok(out) }
}

impl Film {
    /// The world as it was at this tick.
    pub fn world_at(&self, tick: u32) -> World {
        let mut world = self.world.clone();
        apply(&mut world, &self.changes[..self.changes.partition_point(|c| c.tick <= tick)]);
        world
    }

    /// The changes after `from`, up to `to`.
    pub fn changes_between(&self, from: u32, to: u32) -> &[Change] {
        let i = self.changes.partition_point(|c| c.tick <= from);
        let j = self.changes.partition_point(|c| c.tick <= to);
        &self.changes[i..j.max(i)]
    }
}

pub fn apply(world: &mut World, changes: &[Change]) {
    for c in changes {
        // (Where there was only air, nothing is kept.)
        Arc::make_mut(world.entry(c.spot).or_insert_with(|| Arc::new([0; 4096])))[c.at as usize] = c.block;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(x: f64) -> Place {
        Place::new([x, 64.0, -8.5], 350.0 + x as f32 * 20.0, 10.0)
    }

    fn look(flags: u8) -> Look {
        let mut items = [Item::default(); 6];
        items[0] = Item { id: 267, data: 3, color: None, shines: true };
        items[4] = Item { id: 298, data: 0, color: Some(0xFF_0000), shines: false };
        items[5] = Item { id: i32::from(flags), ..Item::default() };
        Look { flags, items }
    }

    fn film() -> Vec<u8> {
        let head = Head {
            game: b"1.8.9".to_vec(),
            server: b"Hypixel".to_vec(),
            mode: b"BED WARS".to_vec(),
            started_epoch_ms: 7,
            low: -4,
            dimension: b"minecraft:the_end".to_vec(),
        };
        let mut w = Writer::new(Vec::new(), &head).unwrap();
        let mut ground = Box::new([0u16; 4096]);
        ground[..256].fill(24 << 4);
        w.section((-1, 2, 3), &ground).unwrap();
        let who = Who {
            id: 12,
            uuid: vec![7; 16],
            name: b"Morrow".to_vec(),
            local: false,
            skin: Some((b"v".to_vec(), b"s".to_vec())),
        };
        w.comes(&who, place(0.0), look(0));
        for n in 1..=100 {
            w.tick(1).unwrap();
            w.is(12, place(f64::from(n) * 0.25), look(if n > 50 { SNEAKS } else { 0 }));
            if n == 40 {
                w.swings(12);
                w.changes((-1, 2, 3), &[(300, 560), (0, 0)]);
                w.mark(12, "Hit from 3.9 blocks".as_bytes());
            }
        }
        w.thing(90, Thing { kind: 1, item: Item { id: 264, ..Item::default() } }, place(3.0));
        w.tick(1).unwrap();
        w.thing(90, Thing::default(), place(3.0));
        w.thing(90, Thing::default(), place(4.0));
        w.said(b"gg");
        w.sign([-3, 60, 40], &[b"Shop".to_vec(), Vec::new(), Vec::new(), b"<-".to_vec()]);
        w.thing_goes(90);
        let row = |name: &str, ping| Row { uuid: name.into(), name: name.into(), shown: b"[A]".to_vec(), ping };
        w.row(0, &row("Morrow", 30));
        w.row(1, &row("Kestrel", 40));
        w.tab(b"above", b"below", &[1, 0]);
        w.board(&Board { title: b"BED WARS".to_vec(), lines: vec![(b"Red".to_vec(), b"9".to_vec())] });
        // Somebody comes back there: one more block is another one now.
        let mut again = ground.clone();
        (again[300], again[0], again[7]) = (560, 0, 16);
        w.section((-1, 2, 3), &again).unwrap();
        w.goes(12);
        w.tick(20).unwrap();
        w.row(0, &row("Morrow", -1));
        w.board(&Board::default());
        w.end().unwrap()
    }

    #[test]
    fn what_was_written_is_read() {
        let bytes = film();
        assert!(bytes.len() < 2000, "{}", bytes.len());
        let f = read(&bytes).unwrap();
        assert_eq!((f.ticks, f.actors.len(), f.marks[0].tick, f.head.mode.as_slice()), (121, 1, 40, &b"BED WARS"[..]));
        let a = &f.actors[0];
        assert_eq!((a.here(0), a.here(100), a.here(101)), (true, true, false));
        assert_eq!(a.place(10.0), place(2.5));
        assert_eq!(a.place(10.5).at[0], 2625, "between two ticks");
        assert_eq!((a.look(50), a.look(51)), (look(0), look(SNEAKS)));
        assert_eq!(a.acts_between(39, 40), [(40, Act::Swings)]);
        assert!(a.acts_between(40, 41).is_empty());
        let block = |tick, at: usize| f.world_at(tick)[&(-1, 2, 3)][at];
        assert_eq!((block(39, 300), block(40, 300), block(39, 0), block(40, 0)), (0, 560, 384, 0));
        assert_eq!((block(100, 7), block(101, 7), block(101, 300), block(101, 0)), (384, 16, 560, 0), "seen again");
        assert_eq!(f.changes.len(), 3);
        let t = &f.things[0];
        assert_eq!((t.thing.kind, t.thing.item.id, t.from, t.to), (1, 264, 100, 101));
        assert_eq!((t.places.len(), t.place(101).at), (2, place(4.0).at));
        assert_eq!(f.said, [(101, b"gg".to_vec())]);
        assert_eq!((f.signs[0].at, &f.signs[0].lines[3][..]), ([-3, 60, 40], &b"<-"[..]));
        let listed = |i: usize| f.tabs[i].1.rows.iter().map(|r| (&r.name[..], r.ping)).collect::<Vec<_>>();
        assert_eq!((f.tabs.len(), f.tabs[0].0, f.tabs[1].0, &f.tabs[1].1.header[..]), (2, 101, 121, &b"above"[..]));
        assert_eq!(listed(0), [(&b"Kestrel"[..], 40), (b"Morrow", 30)]);
        assert_eq!(listed(1)[1], (&b"Morrow"[..], -1));
        assert_eq!(
            (f.boards.len(), &f.boards[0].1.lines[0].1[..], &f.boards[1]),
            (2, &b"9"[..], &(121, Board::default()))
        );
        assert_eq!(head(&bytes).as_ref(), Some(&f.head));
        assert_eq!((f.head.low, &f.head.dimension[..]), (-4, &b"minecraft:the_end"[..]));
    }

    /// The yaw crosses 360 degrees between two ticks: the short way.
    #[test]
    fn a_turn_goes_the_short_way() {
        let mut a = Actor { to: 9, ..Actor::default() };
        a.places = vec![(0, Place { yaw: 35_900, ..Place::default() }), (1, Place { yaw: 100, ..Place::default() })];
        assert_eq!(a.place(0.5).yaw, 36_000);
    }

    /// Seen in every third tick, a pearl flies evenly; what lay for long does not begin to creep.
    #[test]
    fn a_thing_flies_between_two_ticks() {
        let at = |x: f64| Place::new([x, 64.0, 0.0], 0.0, 0.0);
        let t = ThingSeen {
            from: 0,
            to: 60,
            places: vec![(0, at(0.0)), (3, at(6.0)), (50, at(7.0))],
            ..Default::default()
        };
        let x = |tick: f64| t.place_at(tick).pos()[0];
        assert_eq!([0.0, 1.0, 1.5, 3.0, 40.0, 50.0, 55.0].map(x), [0.0, 2.0, 3.0, 6.0, 6.0, 7.0, 7.0]);
    }

    /// Not told to end, for the game crashed: up to the last seconds everything is there.
    #[test]
    fn a_film_without_an_end() {
        let mut w = Writer::new(Vec::new(), &Head { game: "1.8.9".into(), ..Head::default() }).unwrap();
        w.section((0, 0, 0), &[16; 4096]).unwrap();
        for _ in 0..450 {
            w.tick(1).unwrap();
        }
        assert_eq!(read(&w.out).unwrap().ticks, 400);
    }

    /// Whoever joins gets much of the world in one tick.
    #[test]
    fn a_large_world_at_once() {
        let mut w = Writer::new(Vec::new(), &Head { game: "26.3".into(), ..Head::default() }).unwrap();
        w.tick(1).unwrap();
        for i in 0..600u16 {
            w.section((i32::from(i), 0, 1), &std::array::from_fn(|at| at as u16 ^ i)).unwrap();
        }
        w.tick(1).unwrap();
        let f = read(&w.end().unwrap()).unwrap();
        assert_eq!((f.ticks, f.world.len(), f.world[&(599, 0, 1)][1]), (2, 600, 598));
    }

    /// What the checks saw goes along, and does not keep the film from being watched.
    #[test]
    fn what_the_checks_saw() {
        let mut w = Writer::new(Vec::new(), &Head { game: "26.3".into(), ..Head::default() }).unwrap();
        for n in 0..900 {
            w.line(format!("{{\"t\":{n}}}").as_bytes()).unwrap();
            w.tick(1).unwrap();
        }
        let bytes = w.end().unwrap();
        let lines = checks(&bytes).unwrap();
        assert_eq!((lines.iter().filter(|b| **b == b'\n').count(), read(&bytes).unwrap().ticks), (900, 900));
        assert!(lines.starts_with(b"{\"t\":0}\n{\"t\":1}\n") && has_checks(&bytes));
        // An older film gets them afterwards, also one whose end is missing.
        let old = film();
        assert!(!has_checks(&old) && checks(&old).unwrap().is_empty());
        let both = with_checks(&old, &lines).unwrap();
        assert_eq!((checks(&both).unwrap(), read(&both).unwrap().ticks), (lines.clone(), 121));
        let cut = with_checks(&old[..old.len() - 3], &lines).unwrap();
        assert_eq!(checks(&cut).unwrap(), lines);
        assert!(with_checks(b"else", &lines).is_none() && checks(b"else").is_none());
    }

    #[test]
    fn a_film_to_give_away() {
        let mut cleaner = Cleaner::default();
        let bytes = shared(&film(), &mut cleaner).unwrap();
        let f = read(&bytes).unwrap();
        let whole = read(&film()).unwrap();
        assert_eq!(
            (f.ticks, &f.actors[0].places, &f.actors[0].looks),
            (121, &whole.actors[0].places, &whole.actors[0].looks)
        );
        assert_eq!((f.world_at(121), f.things.len()), (whole.world_at(121), 1));
        assert_eq!((&f.actors[0].who.name[..], &f.actors[0].who.skin), (&b"Player1"[..], &None));
        assert_eq!((f.said.len(), f.signs.len(), f.boards.len(), &f.marks[0].what[..]), (0, 0, 0, &b"Hit from 3"[..]));
        let names: Vec<_> = f.tabs[0].1.rows.iter().map(|r| String::from_utf8_lossy(&r.name).into_owned()).collect();
        assert_eq!((names, &f.tabs[0].1.header[..]), (vec!["Player3".to_string(), "Player2".into()], &b""[..]));
        assert!(!pieces(&bytes).unwrap().flatten().collect::<Vec<_>>().windows(6).any(|w| w == b"Morrow"));
        let mut cleaner = Cleaner::that_keeps_names();
        assert_eq!(read(&shared(&film(), &mut cleaner).unwrap()).unwrap().actors[0].who.name, b"Morrow");
        assert!(shared(b"else", &mut cleaner).is_err());
    }

    /// Whatever a file holds: no panic, and what was whole stays.
    #[test]
    fn damaged_films() {
        let bytes = film();
        for n in 0..bytes.len() {
            let _ = read(&bytes[..n]);
            let mut other = bytes.clone();
            other[n] ^= 0x55;
            let _ = (read(&other), head(&other), checks(&other), shared(&other, &mut Cleaner::default()));
        }
        assert!(read(b"VFILM 1\n").is_none() && read(b"else").is_none());
    }
}
