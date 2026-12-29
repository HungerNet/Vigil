//! Writes a zip file whose contents come piece by piece, so that a long recording never is in the memory as a whole.
//!
//! The compression (deflate, RFC 1951) finds what came before within 32 KB and writes it with the fixed codes: little code, and a recording is
//! mostly the line before it once more.

use std::io::{self, Write};

const WINDOW: usize = 32 * 1024;
const PIECE: usize = 64 * 1024;
const SHORTEST: usize = 4;
const LONGEST: usize = 258;
const HASHES: usize = 1 << 15;
/// Of so many earlier places with the same beginning the longest match is taken.
const TRIES: usize = 24;

const LENGTHS: [(u16, u32); 29] = [
    (3, 0),
    (4, 0),
    (5, 0),
    (6, 0),
    (7, 0),
    (8, 0),
    (9, 0),
    (10, 0),
    (11, 1),
    (13, 1),
    (15, 1),
    (17, 1),
    (19, 2),
    (23, 2),
    (27, 2),
    (31, 2),
    (35, 3),
    (43, 3),
    (51, 3),
    (59, 3),
    (67, 4),
    (83, 4),
    (99, 4),
    (115, 4),
    (131, 5),
    (163, 5),
    (195, 5),
    (227, 5),
    (258, 0),
];

/// The number of the class that `value` falls into, and what is left of it.
fn class_of_length(length: usize) -> (u32, u32, u32) {
    let i = LENGTHS.iter().rposition(|(from, _)| usize::from(*from) <= length).unwrap_or(0);
    (257 + i as u32, LENGTHS[i].1, (length - usize::from(LENGTHS[i].0)) as u32)
}

fn class_of_distance(distance: usize) -> (u32, u32, u32) {
    let d = distance as u32 - 1;
    if d < 4 {
        return (d, 0, 0);
    }
    let bits = 31 - d.leading_zeros();
    let more = bits - 1;
    (2 * bits + (d >> more & 1), more, d & ((1 << more) - 1))
}

/// CRC-32 of the bytes so far.
#[derive(Clone, Copy, Debug)]
struct Crc(u32);

impl Crc {
    fn add(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 ^= u32::from(*b);
            for _ in 0..8 {
                self.0 = self.0 >> 1 ^ if self.0 & 1 == 1 { 0xEDB8_8320 } else { 0 };
            }
        }
    }
}

struct Deflate {
    out: Vec<u8>,
    bits: u64,
    count: u32,
    /// The last [`WINDOW`] bytes at the most, and after them what is not written yet.
    text: Vec<u8>,
    done: usize,
    head: Vec<u32>,
    before: Vec<u32>,
}

impl Deflate {
    fn new() -> Deflate {
        Deflate {
            out: Vec::new(),
            bits: 0,
            count: 0,
            text: Vec::new(),
            done: 0,
            head: vec![0; HASHES],
            before: Vec::new(),
        }
    }

    fn put(&mut self, value: u32, count: u32) {
        self.bits |= u64::from(value) << self.count;
        self.count += count;
        while self.count >= 8 {
            self.out.push(self.bits as u8);
            self.bits >>= 8;
            self.count -= 8;
        }
    }

    /// Huffman codes begin with their highest bit.
    fn code(&mut self, code: u32, count: u32) {
        self.put(code.reverse_bits() >> (32 - count), count);
    }

    fn symbol(&mut self, s: u32) {
        match s {
            0..=143 => self.code(0x30 + s, 8),
            144..=255 => self.code(0x190 + s - 144, 9),
            256..=279 => self.code(s - 256, 7),
            _ => self.code(0xC0 + s - 280, 8),
        }
    }

    fn hash(&self, at: usize) -> usize {
        let v = u32::from_le_bytes([self.text[at], self.text[at + 1], self.text[at + 2], self.text[at + 3]]);
        (v.wrapping_mul(0x9E37_79B1) >> 17) as usize
    }

    /// From now on this place can be found (as one more than it is: 0 is none).
    fn remember(&mut self, at: usize) {
        if at + SHORTEST <= self.text.len() {
            let h = self.hash(at);
            self.before[at] = self.head[h];
            self.head[h] = at as u32 + 1;
        }
    }

    fn longest(&self, at: usize) -> (usize, usize) {
        let most = LONGEST.min(self.text.len() - at);
        let (mut best, mut far) = (0, 0);
        if most < SHORTEST {
            return (0, 0);
        }
        let mut from = self.head[self.hash(at)] as usize;
        for _ in 0..TRIES {
            if from == 0 || at - (from - 1) > WINDOW {
                break;
            }
            let start = from - 1;
            let same = (0..most).take_while(|n| self.text[start + n] == self.text[at + n]).count();
            if same > best {
                (best, far) = (same, at - start);
            }
            from = self.before[start] as usize;
        }
        (best, far)
    }

    /// One block with everything that is waiting.
    fn block(&mut self, last: bool) {
        self.put(u32::from(last), 1);
        self.put(1, 2);
        self.head.fill(0);
        self.before.clear();
        self.before.resize(self.text.len(), 0);
        for at in 0..self.done {
            self.remember(at);
        }
        let mut at = self.done;
        while at < self.text.len() {
            let (length, distance) = self.longest(at);
            if length < SHORTEST {
                self.symbol(u32::from(self.text[at]));
                self.remember(at);
                at += 1;
                continue;
            }
            let (class, more, rest) = class_of_length(length);
            self.symbol(class);
            self.put(rest, more);
            let (class, more, rest) = class_of_distance(distance);
            self.code(class, 5);
            self.put(rest, more);
            for n in at..at + length {
                self.remember(n);
            }
            at += length;
        }
        self.symbol(256);
        let keep = self.text.len().saturating_sub(WINDOW);
        self.text.drain(..keep);
        self.done = self.text.len();
    }

    fn add(&mut self, mut bytes: &[u8]) {
        while !bytes.is_empty() {
            let room = PIECE - (self.text.len() - self.done);
            let (now, later) = bytes.split_at(room.min(bytes.len()));
            self.text.extend_from_slice(now);
            bytes = later;
            if self.text.len() - self.done == PIECE {
                self.block(false);
            }
        }
    }

    fn end(&mut self) {
        self.block(true);
        if self.count > 0 {
            self.put(0, 8 - self.count);
        }
    }
}

/// CRC-32 of these bytes.
pub(crate) fn crc(bytes: &[u8]) -> u32 {
    let mut c = Crc(!0);
    c.add(bytes);
    !c.0
}

/// The bytes compressed, as one stream.
pub(crate) fn deflated(bytes: &[u8]) -> Vec<u8> {
    let mut d = Deflate::new();
    d.add(bytes);
    d.end();
    d.out
}

/// Unpacks what [`deflated`] wrote: only its fixed codes are known here. `None`: that is no such stream, or it has more than `most` bytes.
pub(crate) fn inflated(bytes: &[u8], most: usize) -> Option<Vec<u8>> {
    let mut at = 0usize;
    let mut bit = || {
        let b = bytes.get(at / 8)? >> (at % 8) & 1;
        at += 1;
        Some(u32::from(b))
    };
    let mut out = Vec::new();
    loop {
        let last = bit()?;
        if (bit()?, bit()?) != (1, 0) {
            return None;
        }
        loop {
            let mut code = 0;
            for _ in 0..7 {
                code = code << 1 | bit()?;
            }
            let symbol = if code < 24 {
                256 + code
            } else {
                code = code << 1 | bit()?;
                match code {
                    0x30..=0xBF => code - 0x30,
                    0xC0..=0xC7 => 280 + code - 0xC0,
                    _ => 144 + (code << 1 | bit()?) - 0x190,
                }
            };
            if symbol < 256 {
                out.push(symbol as u8);
            } else if symbol == 256 {
                break;
            } else {
                let mut more = |n: u32| -> Option<u32> {
                    let mut v = 0;
                    for i in 0..n {
                        v |= bit()? << i;
                    }
                    Some(v)
                };
                let (from, extra) = *LENGTHS.get(symbol as usize - 257)?;
                let length = u32::from(from) + more(extra)?;
                let mut class = 0;
                for _ in 0..5 {
                    class = class << 1 | more(1)?;
                }
                let extra = (class / 2).saturating_sub(1);
                let distance = if class < 4 { class + 1 } else { ((2 + class % 2) << extra) + 1 + more(extra)? };
                let from = out.len().checked_sub(distance as usize)?;
                for i in 0..length as usize {
                    out.push(out[from + i]);
                }
            }
            if out.len() > most {
                return None;
            }
        }
        if last == 1 {
            return Some(out);
        }
    }
}

struct Entry {
    name: Vec<u8>,
    at: u32,
    crc: u32,
    packed: u32,
    full: u32,
}

/// A zip file that is being written. (Up to 4 GB: more is an error.)
pub struct Zip<W: Write> {
    out: W,
    at: u64,
    entries: Vec<Entry>,
}

impl<W: Write> std::fmt::Debug for Zip<W> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Zip({} files, {} bytes)", self.entries.len(), self.at)
    }
}

/// The names are UTF-8, and the sizes follow the contents.
const FLAGS: u16 = 0x0808;
/// 1980-01-01: a time would say when somebody played.
const DATE: u32 = 0x0021_0000;

fn too_large() -> io::Error {
    io::Error::other("the file is too large")
}

impl<W: Write> Zip<W> {
    pub fn new(out: W) -> Zip<W> {
        Zip { out, at: 0, entries: Vec::new() }
    }

    fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.at += bytes.len() as u64;
        self.out.write_all(bytes)
    }

    /// Adds a file with what `each` gives, one piece after the other, until it has none.
    pub fn file(&mut self, name: &str, mut each: impl FnMut() -> io::Result<Option<Vec<u8>>>) -> io::Result<()> {
        let start = u32::try_from(self.at).map_err(|_| too_large())?;
        let mut head = b"PK\x03\x04\x14\x00".to_vec();
        head.extend(FLAGS.to_le_bytes());
        head.extend(8u16.to_le_bytes());
        head.extend(DATE.to_le_bytes());
        head.extend([0; 12]);
        head.extend((name.len() as u16).to_le_bytes());
        head.extend([0; 2]);
        head.extend(name.as_bytes());
        self.write(&head)?;
        let (mut crc, mut full, mut packed) = (Crc(!0), 0u64, 0u64);
        let mut deflate = Deflate::new();
        loop {
            let piece = each()?;
            match &piece {
                Some(piece) => {
                    crc.add(piece);
                    full += piece.len() as u64;
                    deflate.add(piece);
                }
                None => deflate.end(),
            }
            let ready = std::mem::take(&mut deflate.out);
            packed += ready.len() as u64;
            self.write(&ready)?;
            if piece.is_none() {
                break;
            }
        }
        let small = |n: u64| u32::try_from(n).map_err(|_| too_large());
        let entry = Entry { name: name.into(), at: start, crc: !crc.0, packed: small(packed)?, full: small(full)? };
        let mut tail = b"PK\x07\x08".to_vec();
        for n in [entry.crc, entry.packed, entry.full] {
            tail.extend(n.to_le_bytes());
        }
        self.entries.push(entry);
        self.write(&tail)
    }

    /// The list of the files, at the end.
    pub fn finish(mut self) -> io::Result<W> {
        let start = u32::try_from(self.at).map_err(|_| too_large())?;
        let mut list = Vec::new();
        for e in &self.entries {
            list.extend(b"PK\x01\x02\x14\x00\x14\x00");
            list.extend(FLAGS.to_le_bytes());
            list.extend(8u16.to_le_bytes());
            list.extend(DATE.to_le_bytes());
            for n in [e.crc, e.packed, e.full] {
                list.extend(n.to_le_bytes());
            }
            list.extend((e.name.len() as u16).to_le_bytes());
            list.extend([0; 12]);
            list.extend(e.at.to_le_bytes());
            list.extend(&e.name);
        }
        let count = self.entries.len() as u16;
        let size = list.len() as u32;
        list.extend(b"PK\x05\x06\x00\x00\x00\x00");
        list.extend(count.to_le_bytes());
        list.extend(count.to_le_bytes());
        list.extend(size.to_le_bytes());
        list.extend(start.to_le_bytes());
        list.extend([0; 2]);
        self.write(&list)?;
        self.out.flush()?;
        Ok(self.out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packed(bytes: &[u8], piece: usize) -> Vec<u8> {
        let mut d = Deflate::new();
        bytes.chunks(piece).for_each(|p| d.add(p));
        d.end();
        d.out
    }

    #[test]
    fn what_goes_in_comes_out() {
        let line = |n: usize| {
            format!("{{\"t\":{n},\"p\":[{}.5,64,-{}],\"n\":\"Player{}\"}}\n", n * 7 % 911, n * 31 % 577, n % 9)
        };
        let text: Vec<u8> = (0..9000).flat_map(|n| line(n).into_bytes()).collect();
        let mut noise = 1u32;
        let noisy: Vec<u8> = (0..150_000)
            .map(|_| {
                noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (noise >> 24) as u8
            })
            .collect();
        for (what, bytes) in
            [("nothing", &b""[..]), ("one", b"x"), ("text", &text), ("noise", &noisy), ("zeros", &vec![0; 200_000])]
        {
            for piece in [1000, PIECE, 1 << 20] {
                assert!(
                    inflated(&packed(bytes, piece), 1 << 30).as_deref() == Some(bytes),
                    "{what} in pieces of {piece}"
                );
            }
        }
        assert!(packed(&text, PIECE).len() * 3 < text.len());
        for length in SHORTEST..=LONGEST {
            let (class, bits, rest) = class_of_length(length);
            assert!(class <= 285 && rest < 1 << bits, "{length}");
        }
        for distance in 1..=WINDOW {
            let (class, bits, rest) = class_of_distance(distance);
            assert!(class < 30 && rest < 1 << bits, "{distance}");
        }
    }

    #[test]
    fn a_file_with_two_entries() {
        let mut zip = Zip::new(Vec::new());
        for (name, text) in [("READ ME.txt", "Hello"), ("recording.vtrace", "123456789")] {
            let mut left = Some(text.as_bytes().to_vec());
            zip.file(name, || Ok(left.take())).unwrap();
        }
        let bytes = zip.finish().unwrap();
        assert!(bytes.starts_with(b"PK\x03\x04"));
        let end = &bytes[bytes.len() - 22..];
        assert_eq!((&end[..4], end[8], end[10]), (&b"PK\x05\x06"[..], 2, 2));
        let list = u32::from_le_bytes([end[16], end[17], end[18], end[19]]) as usize;
        assert_eq!(&bytes[list..list + 4], b"PK\x01\x02");
        // The checksum that everybody gives for these nine digits.
        assert!(bytes.windows(4).any(|w| w == 0xCBF4_3926u32.to_le_bytes()));
    }
}
