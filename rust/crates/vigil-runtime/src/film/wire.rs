//! How the game's protocol writes numbers, texts and items, as far as a film needs it, and how its packets are split. The first part is the same
//! in every version; then come the ways of 1.8.9, and those of 26.

use vigil_formats::film::Item;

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
        Packet { out: Vec::with_capacity(32) }.var(i32::from(kind))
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
        self.items(1, item, name, lore)
    }

    /// So many of an item.
    pub fn items(self, n: u8, item: &Item, name: &[u8], lore: &[&[u8]]) -> Packet {
        if item.id < 1 {
            return self.short(-1);
        }
        let p = self.short(item.id.min(i32::from(i16::MAX)) as i16).byte(n).short(item.data as i16);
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

    // ── 26 ─────────────────────────────────────────────────────────────────────────────────────

    /// A place in the world. (The height comes last.)
    #[must_use]
    pub fn spot(self, [x, y, z]: [i32; 3]) -> Packet {
        self.long((i64::from(x) & 0x3FF_FFFF) << 38 | (i64::from(z) & 0x3FF_FFFF) << 12 | i64::from(y) & 0xFFF)
    }

    /// A text in NBT, as Java writes one: what lies beyond 16 bits is two characters.
    #[must_use]
    pub fn string(self, t: &[u8]) -> Packet {
        let mut out = Vec::with_capacity(t.len());
        for c in String::from_utf8_lossy(t).chars() {
            match c as u32 {
                0 => out.extend([0xC0, 0x80]),
                0x1_0000.. => {
                    for half in c.encode_utf16(&mut [0; 2]) {
                        out.extend([
                            0xE0 | (*half >> 12) as u8,
                            0x80 | (*half >> 6 & 63) as u8,
                            0x80 | (*half & 63) as u8,
                        ]);
                    }
                }
                _ => out.extend(c.encode_utf8(&mut [0; 4]).as_bytes()),
            }
        }
        out.truncate(usize::from(u16::MAX));
        self.short(out.len() as u16 as i16).bytes(&out)
    }

    /// The beginning of an entry of NBT: its kind and its name.
    #[must_use]
    pub fn tag(self, kind: u8, name: &[u8]) -> Packet {
        self.byte(kind).string(name)
    }

    /// A line as the game has it: a text in NBT.
    #[must_use]
    pub fn line(self, t: &[u8]) -> Packet {
        self.byte(8).string(t)
    }

    /// How far something flies in a tick, in six bytes: 15 bits each, and by how much they are too small.
    #[must_use]
    pub fn speed(self, v: [f64; 3]) -> Packet {
        let most = v.iter().fold(0f64, |m, v| m.max(v.abs()));
        if most.is_nan() || most < 3.1e-5 {
            return self.byte(0);
        }
        let scale = most.ceil().min(1e9) as u64;
        let more = scale > 3;
        let mut all = scale & 3 | if more { 4 } else { 0 };
        for (k, v) in v.iter().enumerate() {
            let part = ((v / scale as f64).clamp(-1.0, 1.0) * 0.5 + 0.5) * 32_766.0;
            all |= (part.round() as u64) << (3 + 15 * k);
        }
        let p = self.byte(all as u8).byte((all >> 8) as u8).int((all >> 16) as u32 as i32);
        if more { p.var((scale >> 2) as i32) } else { p }
    }

    /// With its length before it, as it is sent.
    pub fn framed(self) -> Vec<u8> {
        let mut all = Vec::with_capacity(self.out.len() + 4);
        varint(&mut all, self.out.len() as i32);
        all.extend(self.out);
        all
    }
}

pub fn varint(out: &mut Vec<u8>, v: i32) {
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
            '\n' => out.extend(b"\\n"),
            '"' | '\\' => out.extend([b'\\', c as u8]),
            c if (c as u32) < 32 => out.push(b' '),
            c => out.extend(c.encode_utf8(&mut [0; 4]).as_bytes()),
        }
    }
    out.extend(b"\"}");
    out
}

/// A piece of a text, and how it is written: its color, and whether it is bold, italic, underlined, struck through, and scrambled.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Piece {
    pub words: Vec<u8>,
    pub color: Option<u32>,
    pub how: [bool; 5],
}

/// A text of these pieces, in the NBT of the network. (The first one is empty: what follows it would take over how it is written.)
pub fn nbt(pieces: &[Piece]) -> Vec<u8> {
    let plain = |p: &Piece| p.color.is_none() && p.how == [false; 5];
    let p = Packet::default();
    if pieces.iter().all(plain) {
        return p.line(&pieces.iter().flat_map(|p| p.words.clone()).collect::<Vec<_>>()).out;
    }
    let p = p.byte(10).tag(8, b"text").string(b"").tag(9, b"extra").byte(10).int(pieces.len() as i32);
    let all = pieces.iter().fold(p, |p, piece| {
        let mut p = p.tag(8, b"text").string(&piece.words);
        if let Some(color) = piece.color {
            p = p.tag(8, b"color").string(format!("#{:06x}", color & 0xFF_FFFF).as_bytes());
        }
        let names = [&b"bold"[..], b"italic", b"underlined", b"strikethrough", b"obfuscated"];
        names.iter().zip(piece.how).filter(|(_, is)| *is).fold(p, |p, (name, _)| p.tag(1, name).byte(1)).byte(0)
    });
    all.byte(0).out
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
    fn a_text_in_pieces() {
        let piece = |words: &str, color| Piece {
            words: words.into(),
            color,
            how: [color.is_some(), false, false, false, false],
        };
        assert_eq!(nbt(&[piece("a", None), piece("b", None)]), *b"\x08\0\x02ab");
        assert_eq!(nbt(&[]), *b"\x08\0\0");
        let colored = nbt(&[piece("a", Some(0x12_AB34))]);
        assert_eq!(
            colored,
            *b"\x0a\x08\0\x04text\0\0\x09\0\x05extra\x0a\0\0\0\x01\x08\0\x04text\0\x01a\x08\0\x05color\0\x07#12ab34\x01\0\x04bold\x01\0\0"
        );
    }

    #[test]
    fn numbers_and_texts() {
        assert_eq!(Packet::new(0).block([8, 64, -3]).framed()[2..], (8i64 << 38 | 64 << 26 | 0x3FF_FFFD).to_be_bytes());
        assert_eq!(
            Packet::new(0).angle(-90.0).at([-0.5, 1.0, 0.0]).framed()[2..],
            [192, 255, 255, 255, 240, 0, 0, 0, 32, 0, 0, 0, 0]
        );
        assert_eq!(chat("a \"b\" \u{a7}c\t".as_bytes()), "{\"text\":\"a \\\"b\\\" \u{a7}c \"}".as_bytes());
        assert_eq!(chat(b"two\nlines"), br#"{"text":"two\nlines"}"#);
        assert_eq!(Packet::new(4).item(&Item::default(), b"", &[]).framed(), [3, 4, 255, 255]);
    }
}
