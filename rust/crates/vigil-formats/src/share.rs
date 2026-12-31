//! A recording that can be given away: what everybody did is all there, who they are is not.
//!
//! Names and account numbers become "Player1", "Player2" and so on, the same for the same player throughout. The chat is left out, and of the
//! server only whether it was Hypixel. If whoever recorded it wants, the names stay; the account numbers never do.

use std::collections::BTreeMap;

use crate::json::Text;
use crate::trace::{self, TraceHeader};

#[derive(Debug, Default)]
pub struct Cleaner {
    /// By the account's number: which player that is, and the name.
    players: BTreeMap<Text, (usize, Text)>,
    names: bool,
}

/// Whether a server's address is one of Hypixel's.
fn is_hypixel(server: &[u8]) -> bool {
    let server = server.to_ascii_lowercase();
    let host = server.split(|b| *b == b':').next().unwrap_or_default();
    let host = host.strip_suffix(b".").unwrap_or(host);
    host == b"hypixel.net" || host.ends_with(b".hypixel.net")
}

impl Cleaner {
    /// One that leaves the players their names.
    pub fn that_keeps_names() -> Self {
        Cleaner { names: true, ..Cleaner::default() }
    }

    /// Only the day is left of the time.
    pub fn day(epoch_ms: f64) -> f64 {
        const DAY: f64 = 86_400_000.0;
        (epoch_ms / DAY).floor() * DAY
    }

    /// What the copy says of the server.
    pub fn server(&self, server: &[u8]) -> Text {
        match server {
            b"" => Text::new(),
            b"Hypixel" => server.to_vec(),
            _ if is_hypixel(server) => b"Hypixel".to_vec(),
            _ => b"another server".to_vec(),
        }
    }

    /// The first line of the copy.
    pub fn header(&self, h: &TraceHeader) -> Vec<u8> {
        trace::header_line(&TraceHeader {
            started_epoch_ms: Self::day(h.started_epoch_ms),
            note: self.server(&h.note),
            ..h.clone()
        })
    }

    /// A line of a recording, whichever it is.
    pub fn line(&mut self, line: &[u8]) -> Result<Vec<u8>, String> {
        if line.starts_with(b"{\"kind\"") { Ok(self.header(&trace::parse_header(line)?)) } else { self.frame(line) }
    }

    /// The name and the account's number of somebody, as they stand in the copy.
    pub fn player(&mut self, name: &[u8], uuid: &[u8]) -> (Text, Text) {
        let next = self.players.len() + 1;
        let key = if uuid.is_empty() { name } else { uuid };
        let (n, _) = *self.players.entry(key.to_vec()).or_insert_with(|| (next, name.to_vec()));
        let name = if self.names && is_players(name) { name.to_vec() } else { name_of(name, n) };
        (name, uuid_of(uuid, n))
    }

    /// One more line, as it stands in the copy. Only what is known to say nothing about anybody goes into it.
    pub fn frame(&mut self, line: &[u8]) -> Result<Vec<u8>, String> {
        let (mut frame, bodies) = trace::parse_frame_with(line)?;
        let mut more = trace::more_of(line)?;
        more.players.iter_mut().filter_map(|(_, look)| look.items.as_mut()).flatten().for_each(registered);
        more.things.iter_mut().for_each(|t| registered(&mut t.kind));
        frame.chat.clear();
        for p in &mut frame.players {
            (p.name, p.uuid) = self.player(&p.name, &p.uuid);
        }
        Ok(trace::frame_line_more(&frame, &bodies, &more))
    }

    /// Who is who: for the one who recorded it, not for the copy. The numbers, the names, and the accounts.
    pub fn who(&self) -> Vec<(usize, Text, Text)> {
        let mut who: Vec<_> = self.players.iter().map(|(key, (n, name))| (*n, name.clone(), key.clone())).collect();
        who.sort();
        who
    }

    pub fn players(&self) -> usize {
        self.players.len()
    }
}

/// A thing has a name of the game's, "minecraft:mace" or "mace". Anything else is no such name.
fn registered(name: &mut Text) {
    let fits = |b: &u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_:./-".contains(b);
    if !name.iter().all(fits) {
        *name = b"?".to_vec();
    }
}

fn is_players(name: &[u8]) -> bool {
    (1..=16).contains(&name.len()) && name.iter().all(|b| b.is_ascii_alphanumeric() || *b == b'_')
}

/// Vigil tells players from a server's own figures by what a name looks like, so that has to stay.
fn name_of(name: &[u8], n: usize) -> Text {
    if is_players(name) {
        return format!("Player{n}").into_bytes();
    }
    String::from_utf8_lossy(name).chars().map(|c| if c.is_alphanumeric() { 'x' } else { c }).collect::<String>().into()
}

/// The same for the kind of an account's number (its 13th digit).
fn uuid_of(uuid: &[u8], n: usize) -> Text {
    if uuid.is_empty() {
        return Text::new();
    }
    let kind = uuid.get(14).filter(|b| b.is_ascii_hexdigit()).map_or('0', |b| char::from(*b));
    format!("00000000-0000-{kind}000-8000-{n:012x}").into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trace::{PlayerFrame, Trace, WorldFrame};

    fn someone(entity_id: i32, name: &str, uuid: &str) -> PlayerFrame {
        PlayerFrame {
            entity_id,
            name: name.into(),
            uuid: uuid.into(),
            pos: [1.5, 64.0, -3.0],
            ..PlayerFrame::default()
        }
    }

    fn copy(t: &Trace) -> Vec<u8> {
        let mut cleaner = Cleaner::default();
        let mut out = cleaner.header(&t.header);
        out.push(b'\n');
        for (i, f) in t.frames.iter().enumerate() {
            out.extend(cleaner.frame(&trace::frame_line_with(f, t.bodies_of(i))).unwrap());
            out.push(b'\n');
        }
        out
    }

    #[test]
    fn nobody_can_be_told_from_the_copy() {
        let (ann, npc) = ("0a1b2c3d-1111-4222-9333-444455556666", "0a1b2c3d-1111-2222-9333-444455556666");
        let header = TraceHeader {
            started_epoch_ms: 1_766_694_123_456.0,
            note: b"mc.Hypixel.net:25565".to_vec(),
            ..TraceHeader::default()
        };
        let frame = |tick, players| WorldFrame {
            tick,
            players,
            chat: vec![b"Annabel: my address is ...".to_vec()],
            context_detail: b"Bed Wars".to_vec(),
            ..WorldFrame::default()
        };
        let t = Trace {
            settings: Vec::new(),
            header,
            frames: vec![
                frame(1, vec![someone(5, "Annabel", ann), someone(6, "\u{a7}cITEM SHOP", npc)]),
                // The same player after a respawn, and somebody without an account's number.
                frame(2, vec![someone(9, "Annabel", ann), someone(7, "Bert_1", "")]),
            ],
            bodies: Vec::new(),
        };
        let bytes = copy(&t);
        let shown = String::from_utf8_lossy(&bytes);
        for secret in ["Annabel", "Bert", "ITEM", "address", "0a1b2c3d", "5556666", "25565", "694123456"] {
            assert!(!shown.contains(secret), "{secret}");
        }
        let back = trace::read(&bytes).unwrap();
        let name = |f: usize, p: usize| String::from_utf8_lossy(&back.frames[f].players[p].name).into_owned();
        assert_eq!((name(0, 0), name(1, 0), name(1, 1)), ("Player1".into(), "Player1".into(), "Player3".into()));
        assert_eq!(name(0, 1), "\u{a7}xxxxx xxxx", "a figure of the server's still looks like one");
        let kind = |p: usize| back.frames[0].players[p].uuid[14];
        assert_eq!((kind(0), kind(1)), (b'4', b'2'));
        assert_eq!(back.header.note, b"Hypixel");
        // What they did is all there.
        assert_eq!(back.frames[0].players[0].pos, [1.5, 64.0, -3.0]);
        assert_eq!((back.frames[1].tick, back.frames[1].context_detail.as_slice()), (2, b"Bed Wars".as_slice()));
    }

    #[test]
    fn names_stay_when_they_are_wanted_and_nothing_else() {
        let id = "0a1b2c3d-1111-4222-9333-444455556666";
        let f = WorldFrame {
            players: vec![someone(5, "Annabel", id), someone(6, "Buy at my-shop.net!", "")],
            chat: vec![b"hello".to_vec()],
            ..WorldFrame::default()
        };
        let copy = Cleaner::that_keeps_names().frame(&trace::frame_line_with(&f, &[])).unwrap();
        let back = trace::parse_frame(&copy).unwrap();
        assert_eq!(back.players[0].name, b"Annabel");
        assert_eq!(back.players[1].name, b"xxx xx xx-xxxx.xxx!");
        let shown = String::from_utf8_lossy(&copy);
        assert!(!shown.contains("0a1b2c3d") && !shown.contains("hello"), "{shown}");
    }

    #[test]
    fn what_they_wear_and_what_flies_about_stays() {
        let f = WorldFrame {
            tick: 3,
            players: vec![someone(5, "Annabel", ""), someone(6, "Bert", "")],
            ..WorldFrame::default()
        };
        let items =
            ["mace", "shield", "netherite_helmet", "elytra", "", "Annabel's boots"].map(|s| s.as_bytes().to_vec());
        let look = trace::Look { items: Some(items), screen: Some([12.5, -3.0]), resistance: Some(0.4) };
        let thing = trace::Thing { kind: b"wind_charge".to_vec(), id: 77, pos: [1.25, 64.5, -3.0] };
        let more = trace::More {
            players: vec![(5, look.clone())],
            things: vec![thing],
            settings: vec![(b"checks.reach.threshold".to_vec(), 3.2)],
        };
        let line = trace::frame_line_more(&f, &[], &more);
        assert_eq!(trace::more_of(&line).unwrap(), more);
        assert_eq!(trace::parse_frame(&line).unwrap(), f, "whoever knows nothing of it reads the rest");
        let copy = Cleaner::default().frame(&line).unwrap();
        assert!(!String::from_utf8_lossy(&copy).contains("Annabel"));
        let left = trace::more_of(&copy).unwrap();
        let mut items = look.items.clone().unwrap();
        items[5] = b"?".to_vec();
        assert_eq!(left.settings, more.settings);
        assert_eq!(
            trace::read(&[trace::header_line(&TraceHeader::default()), copy].join(&b'\n')).unwrap().settings,
            [(0, left.settings)]
        );
        assert_eq!((left.players, left.things), (vec![(5, trace::Look { items: Some(items), ..look })], more.things));
    }

    #[test]
    fn other_servers_are_not_named() {
        for (server, said) in [
            ("hypixel.net", "Hypixel"),
            ("mc.hypixel.net.", "Hypixel"),
            ("myhypixel.net", "another server"),
            ("192.168.1.5:25565", "another server"),
            ("", ""),
        ] {
            let h = TraceHeader { note: server.into(), ..TraceHeader::default() };
            assert_eq!(trace::parse_header(&Cleaner::default().header(&h)).unwrap().note, said.as_bytes(), "{server}");
        }
    }

    #[test]
    fn a_damaged_line_is_an_error() {
        assert!(Cleaner::default().frame(b"{\"t\":1,").is_err());
    }
}
