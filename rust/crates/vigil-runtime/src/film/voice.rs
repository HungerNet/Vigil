//! What a film says to the game, and what the game answers, in the words of one version ([`Voice`]). `session` knows none of them.

use super::numbers::Noise;
use super::wire::{Packet, next};
use super::{new::New, old::Old};
use std::io::{self, Read as _, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::Duration;
use vigil_formats::film::{Act, Board, Head, Item, Look, Place, Section, Sign, Thing, Who};

/// The viewer's number in the game.
pub const VIEWER: i32 = 1;
/// The window with the players' heads.
pub const WINDOW: u8 = 1;

/// What lies in the viewer's hands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Players,
    Slower,
    Jump,
    /// The time runs: a press stops it.
    Runs,
    /// It stands still: a press lets it run.
    Stands,
    Faster,
    Evidence,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Heard {
    /// A line of the chat, with or without the slash of a command.
    Line(Vec<u8>),
    /// Hit somebody, or clicked on them.
    On(i32),
    At([f64; 3]),
    /// Moved the items about.
    Threw,
    /// Used what is in the hand; and which one that is now.
    Used,
    Hand(i16),
    Sneaks,
    /// Clicked in a window: which one, where, and with which button.
    Clicked(i32, i16, u8),
}

/// How a thing goes on from where it is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Flight {
    /// How far it went in a tick of the match: an arrow points that way.
    pub way: [f64; 3],
    /// How far it goes until the next step of the film. The game moves it by that itself, so that it does not stand still in between.
    pub step: [f64; 3],
}

impl Flight {
    /// Whether what was at a place and flew on like this is here now. (No game is told of anything faster than this.)
    pub fn leads(&self, from: Place, here: Place) -> bool {
        let (from, here) = (from.pos(), here.pos());
        self.step != [0.0; 3]
            && (0..3).all(|k| self.step[k].abs() < 3.9 && (from[k] + self.step[k] - here[k]).abs() < 0.02)
    }
}

/// Somebody or something that comes into sight.
#[derive(Clone, Copy, Debug)]
pub struct Comes<'a> {
    pub id: i32,
    pub uuid: [u8; 16],
    /// As it is over their head.
    pub name: &'a [u8],
    pub who: &'a Who,
    pub place: Place,
    pub look: Look,
}

/// Somebody in the list of players.
#[derive(Clone, Copy, Debug)]
pub struct Listed<'a> {
    pub uuid: [u8; 16],
    pub name: &'a [u8],
    pub shown: &'a [u8],
    pub ping: i32,
    /// Which one from above.
    pub rank: usize,
    /// Is not seen by everybody.
    pub hidden: bool,
}

/// Who makes a sound, by the numbers that the game has for that.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Blocks = 4,
    Players = 7,
}

/// A sound: its name in this version, how loud it is, and how high.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sound(pub &'static str, pub f32, pub f32);

/// How somebody hits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blow {
    Falling,
    Running,
    Standing,
    /// From higher than a jump; whether whoever is hit stands on the ground.
    FromAbove(bool),
}

pub trait Voice: Send + Sync {
    fn version(&self) -> &str;
    fn protocol(&self) -> u64;
    /// From the name that the game has told to where the world begins.
    fn enter(&self, link: &mut Link<'_>, name: &[u8], uuid: [u8; 16]) -> io::Result<()>;
    /// The world, without anything in it; it is noon and stays so. Everybody is in one team, whose members see each other when they are invisible.
    fn begin(&self, name: &[u8], uuid: [u8; 16]) -> Vec<Packet>;
    /// Whether the game may only be sent columns when it has said something in the world: it answers them, and until then it cannot.
    fn answers_first(&self) -> bool {
        false
    }
    /// The viewer flies; `through`: they see through somebody's eyes.
    fn fly(&self) -> Vec<Packet>;
    fn go(&self, to: Place) -> Packet;
    fn hand(&self, slot: i16) -> Packet;
    fn title(&self, title: &[u8], below: &[u8]) -> Vec<Packet>;
    fn alive(&self, n: i32) -> Packet;
    fn ends(&self, line: &[u8]) -> Packet;

    fn block(&self, at: [i32; 3], state: u16) -> Packet;
    /// The sound and the pieces of a block that breaks. `state`: what it was.
    fn breaks(&self, at: [i32; 3], state: u16) -> Packet;
    /// A column in full light; `sections`: those with something in them, and which one from below in the film.
    fn column(&self, x: i32, z: i32, sections: &[(u8, &Section)]) -> Vec<Packet>;
    fn forget(&self, x: i32, z: i32) -> Packet;
    /// The game takes no columns but those around this one.
    fn around(&self, _x: i32, _z: i32) -> Option<Packet> {
        None
    }
    fn is_sign(&self, state: u16) -> bool;
    fn sign(&self, sign: &Sign, state: u16) -> Packet;

    /// `None`: the game cannot be shown one of these.
    fn thing(&self, id: i32, thing: &Thing, place: Place, flight: Flight) -> Option<Vec<Packet>>;
    fn thing_moves(&self, id: i32, thing: &Thing, place: Place, flight: Flight) -> Vec<Packet>;
    /// It is where the game has it, and goes on this fast.
    fn thing_goes_on(&self, id: i32, thing: &Thing, step: [f64; 3]) -> Packet;
    /// Whether it would fall while the time stands still.
    fn flies(&self, thing: &Thing) -> bool;

    fn comes(&self, somebody: &Comes<'_>) -> Vec<Packet>;
    fn moves(&self, id: i32, place: Place) -> Vec<Packet>;
    fn looks(&self, id: i32, flags: u8) -> Packet;
    /// `slot`: as in `Look::items`. Nothing where the version has no such slot.
    fn holds(&self, id: i32, slot: usize, item: &Item) -> Option<Packet>;
    /// With its sound, which the game does not make by itself for others: it comes from there.
    fn acts(&self, id: i32, act: Act, at: Place) -> Vec<Packet>;
    /// Somebody or something is gone; `uuid`: a player.
    fn goes(&self, id: i32, uuid: Option<[u8; 16]>) -> Vec<Packet>;
    fn see_through(&self, id: i32) -> Vec<Packet>;

    /// A window with these heads: how each is called.
    fn heads(&self, title: &[u8], names: &[Vec<u8>], lore: &[&[u8]]) -> Vec<Packet>;
    fn close(&self) -> Packet;
    /// `n`: the number that is written on it, from 1.
    fn control(&self, slot: i16, what: Control, name: &[u8], n: u8) -> Packet;
    /// The game believes that it has something at its pointer: it does not.
    fn nothing_at_the_pointer(&self) -> Option<Packet> {
        None
    }

    /// Another board than before; one without lines and a title is none.
    fn board(&self, before: &Board, now: &Board) -> Vec<Packet>;
    /// Before anybody is told to be in the list of players: the viewer is not.
    fn list_begins(&self, _viewer: [u8; 16]) -> Vec<Packet> {
        Vec::new()
    }
    fn around_the_list(&self, header: &[u8], footer: &[u8]) -> Packet;
    /// `new`: the game knows nobody with this number yet.
    fn lists(&self, somebody: &Listed<'_>, new: bool) -> Vec<Packet>;
    /// Somebody of the match is not in the list. Nothing where the version has everybody in it that it shows.
    fn unlists(&self, _uuid: [u8; 16]) -> Option<Packet> {
        None
    }
    /// Somebody who is only in the list is gone from it.
    fn leaves_the_list(&self, uuid: [u8; 16]) -> Packet;

    fn sounds(&self, sound: Sound, source: Source, at: [f64; 3]) -> Packet;
    fn noise(&self, state: u16) -> Option<Noise>;
    /// When it is thrown or shot, and when it breaks or bursts.
    fn flies_off(&self, thing: &Thing) -> Option<Sound>;
    fn bursts(&self, thing: &Thing) -> Option<Sound>;
    /// Whether somebody hits with this item while they use it, without moving their arm.
    fn charges(&self, _with: &Item) -> bool {
        false
    }
    /// A hit with this item. Nothing where the version has no sound for it.
    fn hits(&self, _with: &Item, _how: Blow) -> Option<Sound> {
        None
    }

    fn says(&self, line: &[u8]) -> Packet;
    /// Over the items.
    fn tells(&self, line: &[u8]) -> Packet;
    /// The bar of experience.
    fn progress(&self, part: f32) -> Packet;

    fn hears(&self, packet: &[u8]) -> Option<Heard>;
}

/// `None`: films of that version are not played.
pub fn of(head: &Head) -> Option<Box<dyn Voice>> {
    if head.game == b"1.8.9" { Some(Box::new(Old::new())) } else { Some(Box::new(New::of(head)?)) }
}

/// The connection to a game.
pub struct Link<'a> {
    pub stream: &'a mut TcpStream,
    pub packets: &'a Receiver<Vec<u8>>,
    pub stop: &'a AtomicBool,
}

pub fn ended() -> io::Error {
    io::Error::from(io::ErrorKind::UnexpectedEof)
}

impl Link<'_> {
    pub fn send(&mut self, p: Packet) -> io::Result<()> {
        self.stream.write_all(&p.framed())
    }

    /// The next packet; nobody is waited for longer than ten seconds.
    pub fn next(&mut self) -> io::Result<Vec<u8>> {
        for _ in 0..100 {
            if self.stop.load(Ordering::Relaxed) {
                break;
            }
            match self.packets.recv_timeout(Duration::from_millis(100)) {
                Ok(p) => return Ok(p),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        Err(ended())
    }

    /// The next one of this kind; the others are passed over.
    pub fn wait_for(&mut self, kind: u8) -> io::Result<Vec<u8>> {
        for _ in 0..64 {
            let p = self.next()?;
            if p.first() == Some(&kind) {
                return Ok(p);
            }
        }
        Err(ended())
    }
}

/// Reads packets until the connection ends, or this side is done with it. (Windows does not always wake whoever reads from a connection that
/// its own side has closed. `from` has a time limit for that.)
pub fn listen(mut from: TcpStream, told: &Sender<Vec<u8>>, done: &AtomicBool) {
    use io::ErrorKind::{Interrupted, TimedOut, WouldBlock};
    let (mut buffer, mut piece) = (Vec::new(), [0; 4096]);
    while !done.load(Ordering::Relaxed) {
        let n = match from.read(&mut piece) {
            Ok(n @ 1..) => n,
            Err(e) if matches!(e.kind(), Interrupted | TimedOut | WouldBlock) => continue,
            _ => return,
        };
        buffer.extend(&piece[..n]);
        loop {
            match next(&mut buffer) {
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
}
