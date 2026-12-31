//! The numbers of one version of the game that a film is played with, from a table that `tools/replay/make_tables.py` made.

use std::collections::BTreeMap;
use vigil_formats::film::Section;

/// Each version that films are played in.
const TABLES: [(&str, &str); 6] = [
    ("1.21.11", include_str!("1.21.11.txt")),
    ("26.1.2", include_str!("26.1.2.txt")),
    ("26.2", include_str!("26.2.txt")),
    ("26.3", include_str!("26.3.txt")),
    ("26.4", include_str!("26.4.txt")),
    ("26.4.1", include_str!("26.4.1.txt")),
];

/// The tags of a registry, and the numbers of what belongs to each.
pub type Tags = Vec<(&'static str, Vec<i32>)>;
/// One of the values that the game knows of a player or a thing: which one it is, and of which kind.
pub type Slot = (u8, i32);

#[derive(Debug, Default)]
pub struct Numbers {
    pub version: &'static str,
    pub protocol: u64,
    packets: BTreeMap<(&'static str, &'static str), u8>,
    /// Registries that a server tells: their names, and what is in them.
    pub synced: Vec<(&'static str, Vec<&'static str>)>,
    /// Of each registry.
    pub tags: Vec<(&'static str, Tags)>,
    /// Anything else that has one number: "item book", "sign".
    single: BTreeMap<&'static str, i32>,
    /// What the kinds of things and mobs are called, by their numbers.
    pub kinds: Vec<&'static str>,
    /// A chest's window with so many rows.
    pub chests: Vec<i32>,
    data: BTreeMap<&'static str, Slot>,
    /// The states of blocks that have something in them: the first, the last, and which kind it is.
    holds: Vec<(u16, u16, i32)>,
    pub noises: Noises,
}

/// What a block sounds like.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Noise {
    pub step: &'static str,
    pub place: &'static str,
    pub volume: f32,
    pub pitch: f32,
}

/// Which blocks sound like what: by their states, in 1.8.9 by their numbers.
#[derive(Debug, Default)]
pub struct Noises {
    kinds: Vec<Noise>,
    /// The first, the last, and which kind it is.
    of: Vec<(u16, u16, usize)>,
}

impl Noises {
    /// Those of 1.8.9, of which nothing else is in a table.
    pub fn old() -> Noises {
        let mut all = Noises::default();
        for line in include_str!("1.8.9.txt").lines() {
            let mut words = line.split(' ');
            let kind = words.next().unwrap_or_default();
            all.take(kind, &mut words);
        }
        all
    }

    /// A line of a table, if it is one of these.
    fn take(&mut self, kind: &str, words: &mut std::str::Split<'static, char>) -> Option<()> {
        match kind {
            "noise" => self.kinds.push(Noise {
                step: words.next()?,
                place: words.next()?,
                volume: words.next()?.parse().ok()?,
                pitch: words.next()?.parse().ok()?,
            }),
            "sounds" => {
                self.of.push((words.next()?.parse().ok()?, words.next()?.parse().ok()?, words.next()?.parse().ok()?));
            }
            _ => return None,
        }
        Some(())
    }

    /// `None`: nothing is heard.
    pub fn of(&self, block: u16) -> Option<Noise> {
        let i = self.of.partition_point(|s| s.1 < block);
        self.kinds.get(self.of.get(i).filter(|s| s.0 <= block)?.2).copied()
    }
}

fn numbers<'a>(words: impl Iterator<Item = &'a str>) -> Vec<i32> {
    let mut all = Vec::new();
    for word in words {
        let (from, to) = word.split_once('-').unwrap_or((word, word));
        if let (Ok(from), Ok(to)) = (from.parse::<i32>(), to.parse::<i32>()) {
            all.extend(from..=to);
        }
    }
    all
}

impl Numbers {
    /// None: films are not played in this version.
    pub fn of(version: &[u8]) -> Option<Numbers> {
        let (name, table) = TABLES.iter().find(|t| t.0.as_bytes() == version)?;
        let mut n = Numbers { version: name, ..Numbers::default() };
        for line in table.lines().filter(|l| !l.starts_with('#')) {
            let mut words = line.split(' ');
            let kind = words.next()?;
            let rest = &line[line.len().min(kind.len() + 1)..];
            match kind {
                "version" => {}
                "protocol" => n.protocol = rest.parse().ok()?,
                "packet" => {
                    n.packets.insert((words.next()?, words.next()?), words.next()?.parse().ok()?);
                }
                "synced" => n.synced.push((words.next()?, words.collect())),
                "tag" => {
                    let (of, name) = (words.next()?, words.next()?);
                    if n.tags.last().is_none_or(|t| t.0 != of) {
                        n.tags.push((of, Vec::new()));
                    }
                    n.tags.last_mut()?.1.push((name, numbers(words)));
                }
                "kinds" => n.kinds = words.collect(),
                "chests" => n.chests = numbers(words),
                "noise" | "sounds" => n.noises.take(kind, &mut words)?,
                "data" => {
                    n.data.insert(words.next()?, (words.next()?.parse().ok()?, words.next()?.parse().ok()?));
                }
                "holds" => {
                    n.holds.push((
                        words.next()?.parse().ok()?,
                        words.next()?.parse().ok()?,
                        words.next()?.parse().ok()?,
                    ));
                }
                _ => {
                    let (name, number) = line.rsplit_once(' ')?;
                    n.single.insert(name, number.parse().ok()?);
                }
            }
        }
        Some(n)
    }

    /// The packet of this name; `way`: `c` and `s` are sent while the game is set up and while it is played, `h` is heard.
    pub fn packet(&self, way: &'static str, name: &'static str) -> u8 {
        self.packets.get(&(way, name)).copied().unwrap_or_else(|| {
            debug_assert!(false, "no packet {name}");
            u8::MAX
        })
    }

    pub fn hears(&self, name: &'static str) -> Option<u64> {
        self.packets.get(&("h", name)).map(|n| u64::from(*n))
    }

    /// "item book", "number whack": 0 for what the table does not have.
    pub fn number(&self, what: &str) -> i32 {
        self.single.get(what).copied().unwrap_or(0)
    }

    pub fn data(&self, what: &str) -> Slot {
        self.data.get(what).copied().unwrap_or_default()
    }

    /// Where an entry of a registry that the server tells is in it.
    pub fn place(&self, registry: &str, name: &str) -> i32 {
        let all = self.synced.iter().find(|s| s.0 == registry);
        all.and_then(|s| s.1.iter().position(|n| *n == name)).unwrap_or(0) as i32
    }

    /// Which kind of thing a block in this state has in it: a chest, a sign.
    pub fn holds(&self, state: u16) -> Option<i32> {
        let i = self.holds.partition_point(|h| h.1 < state);
        self.holds.get(i).filter(|h| h.0 <= state).map(|h| h.2)
    }

    /// Whether an entry of a registry belongs to a tag.
    pub fn is(&self, registry: &str, tag: &str, n: i32) -> bool {
        let tags = self.tags.iter().find(|t| t.0 == registry);
        tags.and_then(|t| t.1.iter().find(|t| t.0 == tag)).is_some_and(|t| t.1.contains(&n))
    }

    /// How many bits a state has in a section that lists them all.
    pub fn bits(&self) -> usize {
        (self.number("states").max(2) as u32 - 1).ilog2() as usize + 1
    }

    /// A section as the game reads it from the network.
    pub fn pack(&self, s: &Section, biome: i32, out: &mut Vec<u8>) {
        let count = s.iter().filter(|b| **b != 0).count() as u16;
        // (How many are liquid is not known: as many as there are at the most.)
        if self.protocol >= super::new::V26_1_2 {
            out.extend(count.to_be_bytes());
        }
        out.extend(count.to_be_bytes());
        if s.iter().all(|b| *b == s[0]) {
            out.push(0);
            super::wire::varint(out, i32::from(s[0]));
        } else {
            let bits = self.bits();
            out.push(bits as u8);
            for some in s.chunks(64 / bits) {
                let all = some.iter().enumerate().fold(0u64, |all, (i, b)| all | u64::from(*b) << (i * bits));
                out.extend(all.to_be_bytes());
            }
        }
        out.push(0);
        super::wire::varint(out, biome);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_table_is_whole() {
        for (version, table) in TABLES {
            let n = Numbers::of(version.as_bytes()).unwrap();
            assert!(n.protocol > 700 && n.packets.len() > 40 && n.kinds.len() > 100, "{version}");
            assert_eq!(n.chests.len(), 6);
            assert!(n.number("item book") > 0 && n.number("sign") > 0 && n.number("number whack") > 0);
            assert_eq!(n.kinds[..], n.kinds.iter().copied().filter(|k| !k.contains(':')).collect::<Vec<_>>()[..]);
            assert!(n.synced.iter().any(|s| s.0 == "worldgen/biome") && n.place("dimension_type", "the_nether") > 0);
            let lines = |of: &str| table.lines().filter(|l| l.starts_with(of)).count();
            assert_eq!(n.tags.iter().map(|t| t.1.len()).sum::<usize>(), lines("tag "));
            assert_eq!(n.holds.len(), lines("holds "));
            assert!(n.holds.is_sorted());
            assert_eq!(
                (n.holds(0), n.holds(n.holds[0].0), n.holds(n.holds[0].1)),
                (None, Some(n.holds[0].2), Some(n.holds[0].2))
            );
        }
        assert!(Numbers::of(b"1.8.9").is_none());
    }

    #[test]
    fn what_blocks_sound_like() {
        for (version, table) in TABLES {
            let n = Numbers::of(version.as_bytes()).unwrap();
            let lines = |of: &str| table.lines().filter(|l| l.starts_with(of)).count();
            assert_eq!((n.noises.kinds.len(), n.noises.of.len()), (lines("noise "), lines("sounds ")), "{version}");
            assert!(n.noises.of.is_sorted() && n.noises.of.iter().all(|s| s.2 < n.noises.kinds.len()));
            // (Air, and stone.)
            assert_eq!((n.noises.of(0), n.noises.of(1).map(|s| s.step)), (None, Some("block.stone.step")), "{version}");
            let mace = n.number("item mace");
            assert!(mace > 0 && !n.is("item", "swords", mace) && n.tags.iter().any(|t| t.0 == "item"));
        }
        let old = Noises::old();
        let stone = Noise { step: "step.stone", place: "dig.stone", volume: 1.0, pitch: 1.0 };
        assert_eq!(
            (old.of(1), old.of(0), old.of(8), old.of(35).map(|s| s.step)),
            (Some(stone), None, None, Some("step.cloth"))
        );
    }

    /// What is packed here is what the recorder reads.
    #[test]
    fn a_section_is_packed_as_the_game_does() {
        for (n, counts) in [(Numbers::of(b"1.21.11").unwrap(), 2), (Numbers::of(b"26.3").unwrap(), 4)] {
            for section in [[300u16; 4096], std::array::from_fn(|i| i as u16 * 7)] {
                let mut out = Vec::new();
                n.pack(&section, 5, &mut out);
                assert_eq!(crate::game::modern::film::blocks_of(&out, counts), Some(section));
            }
        }
    }
}
