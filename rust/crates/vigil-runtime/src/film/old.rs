//! 1.8.9 (protocol 47).

use super::voice::{Comes, Control, Flight, Heard, Link, VIEWER, Voice, WINDOW};
use super::wire::{Packet, Read};
use std::io;
use vigil_formats::film::{self, Act, Item, Place, Section, Sign, Thing};

pub struct Old;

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

fn team(what: u8) -> Packet {
    Packet::new(0x3E).text(b"film").byte(what)
}

/// The flags that the game shows of a player, their health, and both layers of the skin.
fn metadata(p: Packet, flags: u8) -> Packet {
    let bits = [(film::BURNS, 1), (film::SNEAKS, 2), (film::SPRINTS, 8), (film::USES, 16), (film::INVISIBLE, 32)];
    let shown = bits.iter().filter(|(f, _)| flags & f != 0).fold(0, |all, (_, bit)| all | bit);
    p.byte(0).byte(shown).byte(3 << 5 | 6).float(20.0).byte(10).byte(127).byte(127)
}

fn angles(place: Place) -> (f64, f64) {
    (f64::from(place.yaw) / 100.0, f64::from(place.pitch) / 100.0)
}

pub fn text_of(id: [u8; 16]) -> String {
    let hex: String = id.iter().map(|b| format!("{b:02x}")).collect();
    [&hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..]].join("-")
}

/// How far something goes in a tick, in 1/8000 of a block.
fn goes(p: Packet, step: [f64; 3]) -> Packet {
    step.iter().fold(p, |p, v| p.short((v * 8000.0).clamp(-31_200.0, 31_200.0) as i16))
}

impl Voice for Old {
    fn version(&self) -> &'static str {
        "1.8.9"
    }
    fn protocol(&self) -> u64 {
        47
    }
    fn enter(&self, link: &mut Link<'_>, name: &[u8], uuid: [u8; 16]) -> io::Result<()> {
        link.send(Packet::new(2).text(text_of(uuid).as_bytes()).text(name))
    }

    fn begin(&self, name: &[u8], uuid: [u8; 16]) -> Vec<Packet> {
        vec![
            // (Adventure: nothing breaks. No other players in the list than the film's.)
            Packet::new(0x01).int(VIEWER).byte(2).byte(0).byte(0).byte(60).text(b"flat").yes(false),
            Packet::new(0x05).block([0, 64, 0]),
            Packet::new(0x03).long(0).long(-6000),
            Packet::new(0x38).var(0).var(1).bytes(&uuid).text(name).var(0).var(2).var(0).yes(false),
            team(0).text(b"").text(b"").text(b"").byte(2).text(b"always").byte(15).var(1).text(name),
        ]
    }

    fn fly(&self) -> Vec<Packet> {
        vec![Packet::new(0x2B).byte(3).float(2.0), Packet::new(0x39).byte(7).float(0.08).float(0.1)]
    }

    fn go(&self, to: Place) -> Packet {
        let [x, y, z] = to.pos();
        let (yaw, pitch) = angles(to);
        Packet::new(0x08).double(x).double(y).double(z).float(yaw as f32).float(pitch as f32).byte(0)
    }
    fn hand(&self, slot: i16) -> Packet {
        Packet::new(0x09).byte(slot as u8)
    }

    fn title(&self, title: &[u8], below: &[u8]) -> Vec<Packet> {
        vec![
            Packet::new(0x45).var(2).int(5).int(50).int(10),
            Packet::new(0x45).var(1).says(below),
            Packet::new(0x45).var(0).says(title),
        ]
    }
    fn alive(&self, n: i32) -> Packet {
        Packet::new(0x00).var(n)
    }
    fn ends(&self, line: &[u8]) -> Packet {
        Packet::new(0x40).says(line)
    }

    fn block(&self, at: [i32; 3], state: u16) -> Packet {
        Packet::new(0x23).block(at).var(i32::from(state))
    }
    fn breaks(&self, at: [i32; 3], state: u16) -> Packet {
        let (id, kind) = (i32::from(state >> 4), i32::from(state & 15));
        Packet::new(0x28).int(2001).block(at).int(id | kind << 12).yes(false)
    }

    fn column(&self, x: i32, z: i32, sections: &[(u8, &Section)]) -> Vec<Packet> {
        // (A column without anything in it would tell the game to forget it.)
        let air = [0; 4096];
        let nothing = [(0, &air)];
        let sections = if sections.is_empty() { &nothing[..] } else { sections };
        let mask = sections.iter().fold(0u16, |m, (y, _)| m | 1 << (y & 15));
        let mut data = Vec::with_capacity(sections.len() * 12_288 + 256);
        for (_, s) in sections {
            data.extend(s.iter().flat_map(|b| b.to_le_bytes()));
        }
        data.resize(data.len() + sections.len() * 2048, 0); // what lamps give
        data.resize(data.len() + sections.len() * 2048, 0xFF); // the sky's light
        data.resize(data.len() + 256, 1); // plains
        vec![Packet::new(0x21).int(x).int(z).yes(true).short(mask as i16).text(&data)]
    }
    fn forget(&self, x: i32, z: i32) -> Packet {
        Packet::new(0x21).int(x).int(z).yes(true).short(0).var(0)
    }

    fn is_sign(&self, state: u16) -> bool {
        matches!(state >> 4, 63 | 68)
    }
    fn sign(&self, sign: &Sign, _state: u16) -> Packet {
        sign.lines.iter().fold(Packet::new(0x33).block(sign.at), |p, line| p.says(line))
    }

    fn thing(&self, id: i32, thing: &Thing, place: Place, flight: Flight) -> Option<Vec<Packet>> {
        let yaw = angles(place).0;
        let fast = |p: Packet| goes(p, flight.step);
        if is_a_mob(thing.kind) {
            let p = Packet::new(0x0F).var(id).byte(thing.kind).at(place.pos()).angle(yaw).angle(0.0).angle(yaw);
            return Some(vec![fast(p).byte(127)]);
        }
        let kind = object(thing.kind)?;
        let p = Packet::new(0x0E).var(id).byte(kind).at(place.pos()).angle(0.0).angle(yaw).int(1);
        let mut all = vec![fast(p)];
        if thing.kind == DROPPED {
            // Which item it is: the entity's tenth value, an item (5).
            all.push(Packet::new(0x1C).var(id).byte(5 << 5 | 10).item(&thing.item, b"", &[]).byte(127));
        }
        Some(all)
    }

    fn thing_moves(&self, id: i32, thing: &Thing, place: Place, flight: Flight) -> Vec<Packet> {
        let yaw = angles(place).0;
        let mut all = vec![Packet::new(0x18).var(id).at(place.pos()).angle(yaw).angle(0.0).yes(false)];
        if is_a_mob(thing.kind) {
            all.push(Packet::new(0x19).var(id).angle(yaw));
        } else {
            all.push(self.thing_goes_on(id, thing, flight.step));
        }
        all
    }
    fn thing_goes_on(&self, id: i32, _: &Thing, step: [f64; 3]) -> Packet {
        goes(Packet::new(0x12).var(id), step)
    }
    fn flies(&self, thing: &Thing) -> bool {
        (10..=22).contains(&thing.kind)
    }

    fn comes(&self, c: &Comes<'_>) -> Vec<Packet> {
        let p = Packet::new(0x38).var(0).var(1).bytes(&c.uuid).text(c.name);
        let p = match &c.who.skin {
            Some((value, signature)) => p.var(1).text(b"textures").text(value).yes(true).text(signature),
            None => p.var(0),
        };
        let (yaw, pitch) = angles(c.place);
        let held = c.look.items[0].id.clamp(0, i32::from(i16::MAX)) as i16;
        let body = Packet::new(0x0C).var(c.id).bytes(&c.uuid).at(c.place.pos()).angle(yaw).angle(pitch).short(held);
        vec![
            p.var(0).var(0).yes(false),
            team(3).var(1).text(c.name),
            metadata(body, c.look.flags),
            Packet::new(0x19).var(c.id).angle(yaw),
        ]
    }

    fn moves(&self, id: i32, place: Place) -> Vec<Packet> {
        let (yaw, pitch) = angles(place);
        vec![
            Packet::new(0x18).var(id).at(place.pos()).angle(yaw).angle(pitch).yes(true),
            Packet::new(0x19).var(id).angle(yaw),
        ]
    }
    fn looks(&self, id: i32, flags: u8) -> Packet {
        metadata(Packet::new(0x1C).var(id), flags)
    }
    fn holds(&self, id: i32, slot: usize, item: &Item) -> Option<Packet> {
        (slot < 5).then(|| Packet::new(0x04).var(id).short(slot as i16).item(item, b"", &[]))
    }
    fn acts(&self, id: i32, act: Act, at: Place) -> Vec<Packet> {
        match act {
            Act::Swings => vec![Packet::new(0x0B).var(id).byte(0)],
            Act::Hurt => {
                let sound = Packet::new(0x29).text(b"game.player.hurt");
                let sound = at.pos().iter().fold(sound, |p, v| p.int((v * 8.0) as i32));
                vec![Packet::new(0x1A).int(id).byte(2), sound.float(1.0).byte(63)]
            }
        }
    }

    fn goes(&self, id: i32, uuid: Option<[u8; 16]>) -> Vec<Packet> {
        let mut all = vec![Packet::new(0x13).var(1).var(id)];
        all.extend(uuid.map(|uuid| Packet::new(0x38).var(4).var(1).bytes(&uuid)));
        all
    }
    fn see_through(&self, id: i32) -> Vec<Packet> {
        let mut all = Vec::new();
        if id != VIEWER {
            all.push(Packet::new(0x2B).byte(3).float(3.0));
        }
        all.push(Packet::new(0x43).var(id));
        all
    }

    fn heads(&self, title: &[u8], names: &[Vec<u8>], lore: &[&[u8]]) -> Vec<Packet> {
        let size = names.len().div_ceil(9).max(1) * 9;
        let head = Item { id: 397, data: 3, ..Item::default() };
        let open = Packet::new(0x2D).byte(WINDOW).text(b"minecraft:chest").says(title).byte(size as u8);
        let mut p = Packet::new(0x30).byte(WINDOW).short(size as i16);
        for i in 0..size {
            p = match names.get(i) {
                Some(name) => p.item(&head, name, lore),
                None => p.item(&Item::default(), b"", &[]),
            };
        }
        vec![open, p]
    }
    fn close(&self) -> Packet {
        Packet::new(0x2E).byte(WINDOW)
    }

    fn control(&self, slot: i16, what: Control, name: &[u8], n: u8) -> Packet {
        let (id, data) = match what {
            Control::Players => (345, 0),
            Control::Slower => (341, 0),
            Control::Jump => (262, 0),
            Control::Runs => (351, 10),
            Control::Stands => (351, 1),
            Control::Faster => (353, 0),
            Control::Evidence => (340, 0),
        };
        // (Slots 36 to 44 of their inventory.)
        Packet::new(0x2F).byte(0).short(36 + slot).items(n, &Item { id, data, ..Item::default() }, name, &[])
    }
    fn nothing_at_the_pointer(&self) -> Option<Packet> {
        Some(Packet::new(0x2F).byte(255).short(-1).short(-1))
    }

    fn says(&self, line: &[u8]) -> Packet {
        Packet::new(0x02).says(line).byte(0)
    }
    fn tells(&self, line: &[u8]) -> Packet {
        Packet::new(0x02).says(line).byte(2)
    }
    fn progress(&self, part: f32) -> Packet {
        Packet::new(0x1F).float(part).var(0).var(0)
    }

    fn hears(&self, packet: &[u8]) -> Option<Heard> {
        let mut r = Read(packet);
        Some(match r.var()? {
            0x01 => Heard::Line(r.text()?.to_vec()),
            0x02 => match (r.var()?, r.var()?) {
                (id, 0 | 1) => Heard::On(i32::try_from(id).ok()?),
                _ => return None,
            },
            0x04 | 0x06 => Heard::At([r.double()?, r.double()?, r.double()?]),
            0x07 if matches!(r.byte()?, 3 | 4) => Heard::Threw,
            0x08 => Heard::Used,
            0x09 => Heard::Hand(r.short()?),
            0x0B if r.var().is_some() && r.var()? == 0 => Heard::Sneaks,
            0x0E => Heard::Clicked(i32::from(r.byte()?), r.short()?, r.byte()?),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_id_as_text() {
        let id = *b"VigilF\x40\0\x80\0\0\0\0\0\x01\x02";
        assert_eq!(super::text_of(id), "56696769-6c46-4000-8000-000000000102");
    }
}
