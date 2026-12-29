//! The seconds around a piece of evidence: where a few players stood and looked in each tick, and who hit whom. It is what the replay in the
//! Evidence tab draws. The engine records it (`vigil_detection::engine::clips`), and a saved profile keeps it.

use crate::json::{Text, Value};
use crate::{clip as cut, to_f32};

/// The most ticks of one clip (a minute; up to 1.0-alpha.10 ten seconds, and that version reads as much of a longer one), players in it, hits
/// in it, and clips of one player.
pub const MAX_TICKS: usize = 1200;
pub const MAX_PLAYERS: usize = 10;
pub const MAX_HITS: usize = 256;
pub const MAX_CLIPS: usize = 16;
const MAX_NAME: usize = 64;

/// What is true of a player in a tick ([`Place::flags`]).
pub const HERE: u8 = 1;
pub const SWINGS: u8 = 2;
pub const HURT: u8 = 4;
pub const SNEAKS: u8 = 8;
pub const ON_GROUND: u8 = 16;
pub const INVISIBLE: u8 = 32;
pub const USES: u8 = 64;

/// A player in one tick. Without [`HERE`] nothing else is known.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    /// Of the feet, from the clip's origin on (blocks).
    pub at: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub flags: u8,
}

impl Place {
    pub fn is(&self, flag: u8) -> bool {
        self.flags & flag != 0
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Actor {
    pub name: Text,
    /// One for each tick of the clip.
    pub places: Vec<Place>,
}

/// A hit as Vigil measured it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hit {
    /// Which tick of the clip.
    pub at: usize,
    /// Which of the players.
    pub by: usize,
    pub on: usize,
    /// From the eye to the closest point that counts, and how far the weapon reaches (blocks).
    pub reach: f32,
    pub allowed: f32,
    /// How far beside the victim the attacker looked (degrees).
    pub beside: f32,
    /// The attacker's eye and the victim's feet that this was measured from.
    pub eye: [f32; 3],
    pub feet: [f32; 3],
}

/// The first player is the one whom the evidence is about.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Clip {
    /// The engine's tick and time of the first tick.
    pub tick: i64,
    pub time_ms: f64,
    pub origin: [f64; 3],
    pub actors: Vec<Actor>,
    pub hits: Vec<Hit>,
    /// How strong the strongest evidence in it is; not kept in a file.
    pub worth: f32,
}

impl Clip {
    /// How many ticks it has.
    pub fn len(&self) -> usize {
        self.actors.first().map_or(0, |a| a.places.len())
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Which of its ticks this one of the engine's is.
    pub fn index_of(&self, tick: i64) -> Option<usize> {
        usize::try_from(tick - self.tick).ok().filter(|&i| i < self.len())
    }

    /// The memory it takes.
    pub fn bytes(&self) -> usize {
        let actors = self.actors.iter().map(|a| a.name.capacity() + a.places.capacity() * size_of::<Place>());
        size_of::<Clip>()
            + self.actors.capacity() * size_of::<Actor>()
            + self.hits.capacity() * size_of::<Hit>()
            + actors.sum::<usize>()
    }

    /// Gives back what was only there to grow into.
    pub fn shrink(&mut self) {
        self.actors.iter_mut().for_each(|a| a.places.shrink_to_fit());
        self.actors.shrink_to_fit();
        self.hits.shrink_to_fit();
    }

    /// In a file: a player's places are one text of whole numbers, six for each tick (thousandths of a block, hundredths of a degree, flags),
    /// each but the flags as the difference from the tick before. That is a quarter of what a list of numbers takes.
    pub fn to_value(&self) -> Value {
        let mut v = Value::object();
        v.set("tick", Value::Number(self.tick as f64));
        v.set("time", Value::Number(self.time_ms));
        v.set("origin", Value::Array(self.origin.iter().map(|&x| Value::Number(x)).collect()));
        let mut players = Value::array();
        for a in &self.actors {
            let mut p = Value::object();
            p.set("name", Value::from(&a.name));
            p.set("places", Value::from(written(&a.places).as_str()));
            players.push(p);
        }
        v.set("players", players);
        let mut hits = Value::array();
        for h in &self.hits {
            let ints = [h.at, h.by, h.on].map(|n| n as f64);
            let rest = [h.reach, h.allowed, h.beside].into_iter().chain(h.eye).chain(h.feet).map(rounded);
            hits.push(Value::Array(ints.into_iter().chain(rest).map(Value::Number).collect()));
        }
        v.set("hits", hits);
        v
    }

    /// `None`: nothing that could be shown. The file may be somebody else's: everything in it is bounded.
    pub fn from_value(v: &Value) -> Option<Clip> {
        let origin = v.get("origin");
        let mut c = Clip {
            tick: v.get("tick").as_number() as i64,
            time_ms: v.get("time").as_number(),
            origin: [0, 1, 2].map(|i| origin.at(i).as_number()),
            ..Clip::default()
        };
        if !c.time_ms.is_finite() || c.origin.iter().any(|x| !x.is_finite()) || c.tick.unsigned_abs() > 1 << 52 {
            return None;
        }
        for p in v.get("players").items().iter().take(MAX_PLAYERS) {
            let places = read(p.get("places").as_bytes())?;
            if places.is_empty() || c.actors.first().is_some_and(|a| a.places.len() != places.len()) {
                return None;
            }
            c.actors.push(Actor { name: cut(p.get("name").as_bytes(), MAX_NAME), places });
        }
        for h in v.get("hits").items().iter().take(MAX_HITS) {
            let n = |i: usize| h.at(i).as_number();
            let f = |i: usize| to_f32(n(i));
            let hit = Hit {
                at: n(0) as usize,
                by: n(1) as usize,
                on: n(2) as usize,
                reach: f(3),
                allowed: f(4),
                beside: f(5),
                eye: [f(6), f(7), f(8)],
                feet: [f(9), f(10), f(11)],
            };
            let numbers = [hit.reach, hit.allowed, hit.beside].into_iter().chain(hit.eye).chain(hit.feet);
            let known = hit.at < c.len() && hit.by < c.actors.len() && hit.on < c.actors.len();
            if known && numbers.into_iter().all(f32::is_finite) {
                c.hits.push(hit);
            }
        }
        (!c.is_empty()).then_some(c)
    }
}

fn rounded(v: f32) -> f64 {
    (f64::from(v) * 1000.0).round() / 1000.0
}

fn written(places: &[Place]) -> String {
    let mut out = String::with_capacity(places.len() * 16);
    let mut before = [0i64; 5];
    for p in places {
        let now = [p.at[0] * 1000.0, p.at[1] * 1000.0, p.at[2] * 1000.0, p.yaw * 100.0, p.pitch * 100.0]
            .map(|v| v.round() as i64);
        for (n, b) in now.iter().zip(before) {
            out += &format!("{} ", n - b);
        }
        out += &format!("{} ", p.flags);
        before = now;
    }
    out.pop();
    out
}

/// `None`: these are no places. What is more than a clip may have is left out.
fn read(text: &[u8]) -> Option<Vec<Place>> {
    let mut words = std::str::from_utf8(text).ok()?.split_ascii_whitespace();
    let mut sum = [0i64; 5];
    let mut out = Vec::new();
    while out.len() < MAX_TICKS {
        let Some(mut word) = words.next() else { break };
        for s in &mut sum {
            // (Nobody is farther than this from where a clip began.)
            *s = s.checked_add(word.parse().ok()?).filter(|v| v.abs() < 1 << 40)?;
            word = words.next()?;
        }
        out.push(Place {
            at: [0, 1, 2].map(|i| sum[i] as f32 / 1000.0),
            yaw: sum[3] as f32 / 100.0,
            pitch: sum[4] as f32 / 100.0,
            flags: word.parse().ok()?,
        });
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json;

    fn clip() -> Clip {
        let places = |x: f32| {
            (0..40)
                .map(|i| Place {
                    at: [x + i as f32 * 0.25, 1.5, -2.125],
                    yaw: 90.5 - i as f32,
                    pitch: -12.25,
                    flags: if i < 3 { 0 } else { HERE | SWINGS },
                })
                .collect()
        };
        Clip {
            tick: 1234,
            time_ms: 61_700.0,
            origin: [1000.5, 64.0, -20_000.25],
            actors: vec![
                Actor { name: b"Suspect".to_vec(), places: places(0.0) },
                Actor { name: b"Victim".to_vec(), places: places(3.0) },
            ],
            hits: vec![Hit {
                at: 20,
                by: 0,
                on: 1,
                reach: 3.5,
                allowed: 3.0,
                beside: 12.5,
                eye: [1.0, 1.625, 0.0],
                feet: [4.5, 0.0, 0.25],
            }],
            worth: 0.0,
        }
    }

    #[test]
    fn a_file_keeps_a_clip() {
        let c = clip();
        let text = json::write(&c.to_value(), 1);
        assert_eq!(Clip::from_value(&json::parse(&text).unwrap()), Some(c.clone()));
        assert!(text.len() < c.bytes(), "{} bytes", text.len());
        assert_eq!((c.len(), c.index_of(1234), c.index_of(1273), c.index_of(1274)), (40, Some(0), Some(39), None));
    }

    /// Files come from other people.
    #[test]
    fn what_is_no_clip_is_left_out() {
        let parse = |t: &str| Clip::from_value(&json::parse(t.as_bytes()).unwrap());
        assert_eq!(parse("{}"), None);
        assert_eq!(parse(r#"{"players":[{"name":"A","places":""}]}"#), None);
        assert_eq!(parse(r#"{"players":[{"name":"A","places":"1 2 3"}]}"#), None, "half a place");
        assert_eq!(parse(r#"{"players":[{"name":"A","places":"1 2 3 4 5 999"}]}"#), None, "no flags");
        assert_eq!(parse(r#"{"players":[{"name":"A","places":"9223372036854775807 2 3 4 5 1"}]}"#), None);
        let two =
            r#"{"players":[{"name":"A","places":"0 0 0 0 0 1"},{"name":"B","places":"0 0 0 0 0 1 0 0 0 0 0 1"}]}"#;
        assert_eq!(parse(two), None, "of another length");
        let long = format!(r#"{{"players":[{{"name":"A","places":"{}"}}]}}"#, "1 0 0 0 0 1 ".repeat(5000));
        assert_eq!(parse(&long).unwrap().len(), MAX_TICKS);
        let hits = r#"{"players":[{"name":"A","places":"0 0 0 0 0 1"}],"hits":[[5,0,0],[0,7,0],[-1,0,0,1e999],[0,0,0,3,3,0]]}"#;
        assert!(parse(hits).is_none_or(|c| c.hits.iter().all(|h| h.at == 0 && h.by == 0 && h.reach.is_finite())));
    }
}
