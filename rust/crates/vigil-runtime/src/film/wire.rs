//! Minecraft 1.8.9's protocol (version 47), as far as a film needs it: how its numbers, texts and items are written, and its packets split.

use vigil_formats::film::{Item, Section};

pub const PROTOCOL: u64 = 47;
/// The largest packet that the game would send here (bytes): a typed line, a click with an item.
const MOST: usize = 64 << 10;

#[derive(Debug, Default)]
pub struct Packet {
    out: Vec<u8>,
}

macro_rules! numbers {
    ($($name:ident: $of:ty),*) => { $(
        #[must_use]
        pub fn $name(mut self, v: $of) -> Packet {
            self.out.extend(v.to_be_bytes());
            self
        }
    )* };
}

impl Packet {
    pub fn new(kind: u8) -> Packet {
        Packet { out: vec![kind] }
    }

    numbers!(byte: u8, short: i16, int: i32, long: i64, float: f32, double: f64);

    #[must_use]
    pub fn yes(self, v: bool) -> Packet {
        self.byte(u8::from(v))
    }

    #[must_use]
    pub fn var(mut self, v: i32) -> Packet {
        varint(&mut self.out, v);
        self
    }

    #[must_use]
    pub fn text(mut self, t: &[u8]) -> Packet {
        varint(&mut self.out, t.len() as i32);
        self.out.extend(t);
        self
    }

    /// A line as the game's chat has it.
    #[must_use]
    pub fn says(self, line: &[u8]) -> Packet {
        self.text(&chat(line))
    }

    #[must_use]
    pub fn bytes(mut self, b: &[u8]) -> Packet {
        self.out.extend(b);
        self
    }

    #[must_use]
    pub fn angle(self, degrees: f64) -> Packet {
        self.byte((degrees * 256.0 / 360.0).floor() as i64 as u8)
    }

    /// In steps of 1/32 of a block.
    #[must_use]
    pub fn at(self, pos: [f64; 3]) -> Packet {
        pos.iter().fold(self, |p, v| p.int((v * 32.0).floor() as i32))
    }

    #[must_use]
    pub fn block(self, [x, y, z]: [i32; 3]) -> Packet {
        self.long((i64::from(x) & 0x3FF_FFFF) << 38 | (i64::from(y) & 0xFFF) << 26 | i64::from(z) & 0x3FF_FFFF)
    }

    /// `name` and `lore` are what a pointer over it says.
    #[must_use]
    pub fn item(self, item: &Item, name: &[u8], lore: &[&[u8]]) -> Packet {
        if item.id < 1 {
            return self.short(-1);
        }
        let p = self.short(item.id.min(i32::from(i16::MAX)) as i16).byte(1).short(item.data as i16);
        if name.is_empty() && item.color.is_none() && !item.shines {
            return p.byte(0);
        }
        // NBT: a compound without a name, one in it, and an empty list of enchantments, which is enough for the shine.
        let tag = |p: Packet, kind: u8, name: &[u8]| p.byte(kind).short(name.len() as i16).bytes(name);
        let string = |p: Packet, t: &[u8]| p.short(t.len() as i16).bytes(t);
        let mut p = tag(tag(p, 10, b""), 10, b"display");
        if !name.is_empty() {
            p = string(tag(p, 8, b"Name"), name);
        }
        if !lore.is_empty() {
            p = tag(p, 9, b"Lore").byte(8).int(lore.len() as i32);
            p = lore.iter().fold(p, |p, line| string(p, line));
        }
        if let Some(color) = item.color {
            p = tag(p, 3, b"color").int(color as i32);
        }
        p = p.byte(0);
        if item.shines {
            p = tag(p, 9, b"ench").byte(10).int(0);
        }
        p.byte(0)
    }

    /// With its length before it, as it is sent.
    pub fn framed(self) -> Vec<u8> {
        let mut all = Vec::with_capacity(self.out.len() + 4);
        varint(&mut all, self.out.len() as i32);
        all.extend(self.out);
        all
    }
}

fn varint(out: &mut Vec<u8>, v: i32) {
    let mut v = v as u32;
    while v > 127 {
        out.push(v as u8 | 128);
        v >>= 7;
    }
    out.push(v as u8);
}

/// `{"text": …}`
pub fn chat(line: &[u8]) -> Vec<u8> {
    let mut out = b"{\"text\":\"".to_vec();
    for c in String::from_utf8_lossy(line).chars() {
        match c {
            '"' | '\\' => out.extend([b'\\', c as u8]),
            c if (c as u32) < 32 => out.push(b' '),
            c => out.extend(c.encode_utf8(&mut [0; 4]).as_bytes()),
        }
    }
    out.extend(b"\"}");
    out
}

/// A column of the world in full light; `sections`: those with something in them, and how high each is, from below.
pub fn column(x: i32, z: i32, sections: &[(u8, &Section)]) -> Packet {
    let mask = sections.iter().fold(0u16, |m, (y, _)| m | 1 << (y & 15));
    let mut data = Vec::with_capacity(sections.len() * 12_288 + 256);
    for (_, s) in sections {
        data.extend(s.iter().flat_map(|b| b.to_le_bytes()));
    }
    data.resize(data.len() + sections.len() * 2048, 0); // what lamps give
    data.resize(data.len() + sections.len() * 2048, 0xFF); // the sky's light
    data.resize(data.len() + 256, 1); // plains
    Packet::new(0x21).int(x).int(z).yes(true).short(mask as i16).text(&data)
}

pub fn forget_column(x: i32, z: i32) -> Packet {
    Packet::new(0x21).int(x).int(z).yes(true).short(0).var(0)
}

/// What a packet of the game holds, read from the front. Everything is `None` past its end.
#[derive(Clone, Copy, Debug)]
pub struct Read<'a>(pub &'a [u8]);

impl<'a> Read<'a> {
    pub fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n)?;
        self.0 = b;
        Some(a)
    }
    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }
    pub fn byte(&mut self) -> Option<u8> {
        Some(self.array::<1>()?[0])
    }
    pub fn short(&mut self) -> Option<i16> {
        self.array().map(i16::from_be_bytes)
    }
    pub fn double(&mut self) -> Option<f64> {
        self.array().map(f64::from_be_bytes).filter(|v| v.is_finite())
    }
    pub fn var(&mut self) -> Option<u64> {
        let mut n = 0;
        for shift in (0..35).step_by(7) {
            let b = self.byte()?;
            n |= u64::from(b & 127) << shift;
            if b < 128 {
                return Some(n);
            }
        }
        None
    }
    pub fn text(&mut self) -> Option<&'a [u8]> {
        let n = self.var()?;
        self.take(usize::try_from(n).ok()?)
    }
}

/// The next whole packet, taken out of `buffer`. `Some(None)`: more has to come first; `None`: that is not Minecraft.
pub fn next(buffer: &mut Vec<u8>) -> Option<Option<Vec<u8>>> {
    let mut r = Read(buffer);
    let Some(size) = r.var() else { return (buffer.len() < 5).then_some(None) };
    let size = usize::try_from(size).ok().filter(|n| (1..=MOST).contains(n))?;
    let head = buffer.len() - r.0.len();
    if r.0.len() < size {
        return Some(None);
    }
    let packet = buffer[head..head + size].to_vec();
    buffer.drain(..head + size);
    Some(Some(packet))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packets_are_split() {
        let mut b = Packet::new(1).text(b"/pause").framed();
        let second = Packet::new(9).short(4).framed();
        b.extend(&second[..2]);
        let first = next(&mut b).unwrap().unwrap();
        assert_eq!((first[0], Read(&first[1..]).text()), (1, Some(&b"/pause"[..])));
        assert_eq!(next(&mut b), Some(None));
        b.extend(&second[2..]);
        assert_eq!(next(&mut b), Some(Some(vec![9, 0, 4])));
        assert_eq!((next(&mut b), next(&mut b"GET / HTTP/1.1".to_vec())), (Some(None), Some(None)));
        assert_eq!(next(&mut vec![0xFF; 9]), None);
    }

    #[test]
    fn numbers_and_texts() {
        assert_eq!(Packet::new(0).block([8, 64, -3]).framed()[2..], (8i64 << 38 | 64 << 26 | 0x3FF_FFFD).to_be_bytes());
        assert_eq!(
            Packet::new(0).angle(-90.0).at([-0.5, 1.0, 0.0]).framed()[2..],
            [192, 255, 255, 255, 240, 0, 0, 0, 32, 0, 0, 0, 0]
        );
        assert_eq!(chat("a \"b\" \u{a7}c\n".as_bytes()), "{\"text\":\"a \\\"b\\\" \u{a7}c \"}".as_bytes());
        assert_eq!(Packet::new(4).item(&Item::default(), b"", &[]).framed(), [3, 4, 255, 255]);
    }
}
