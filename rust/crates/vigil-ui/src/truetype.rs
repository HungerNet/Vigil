//! Characters of a TrueType font as pictures, without the system's help (docs/plans/LINUX_MACOS.md): on systems without GDI, `font`
//! draws Vigil's own four fonts with it.
//!
//! It reads the tables `head`, `hhea`, `OS/2`, `hmtx`, `cmap` (formats 4 and 12), `loca` and `glyf` (simple and compound shapes). It
//! does not run the font's instructions for small sizes; instead, small letters are stretched to a whole number of pixels, which is most of what
//! those do for these fonts. In a damaged file characters are missing or odd; nothing panics.

/// Lines, joined: the outline of a shape in pixels, y upwards from the baseline.
type Point = (f32, f32);

/// How far a line may be from the curve it stands for, in pixels.
const NEAR: f32 = 0.05;
/// Shapes made of shapes made of shapes …, and how many outlines they may have together: more is a damaged file.
const DEPTH: u32 = 6;
const OUTLINES: usize = 500;
/// What the arithmetic may be off by, in pixels: that alone makes no picture larger.
const HAIR: f32 = 1.0 / 512.0;

/// A font, as its file's bytes.
#[derive(Clone, Copy)]
pub struct TrueType<'a> {
    glyf: &'a [u8],
    loca: &'a [u8],
    hmtx: &'a [u8],
    /// The part of `cmap` that is used.
    characters: &'a [u8],
    long_places: bool,
    /// Units of the font for the size of a letter.
    units: f32,
    ascent: f32,
    descent: f32,
    small_letters: f32,
    /// How many shapes have a width of their own.
    widths: usize,
}

impl std::fmt::Debug for TrueType<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "TrueType({} bytes of shapes)", self.glyf.len())
    }
}

/// A character's picture: `coverage` (0 to 1) in rows from the top, its place from the pen on the baseline, and how far the pen moves.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shape {
    pub advance: i32,
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    pub coverage: Vec<f32>,
}

fn bytes<const N: usize>(d: &[u8], at: usize) -> Option<[u8; N]> {
    d.get(at..at.checked_add(N)?)?.try_into().ok()
}
fn u16_at(d: &[u8], at: usize) -> Option<u16> {
    bytes(d, at).map(u16::from_be_bytes)
}
fn i16_at(d: &[u8], at: usize) -> Option<i16> {
    bytes(d, at).map(i16::from_be_bytes)
}
fn u32_at(d: &[u8], at: usize) -> Option<u32> {
    bytes(d, at).map(u32::from_be_bytes)
}

/// The table of this name.
fn table<'a>(file: &'a [u8], name: &[u8; 4]) -> Option<&'a [u8]> {
    let count = usize::from(u16_at(file, 4)?);
    let entry = (0..count).map(|i| 12 + 16 * i).find(|&at| bytes::<4>(file, at).as_ref() == Some(name))?;
    let (from, length) = (u32_at(file, entry + 8)? as usize, u32_at(file, entry + 12)? as usize);
    file.get(from..from.checked_add(length)?)
}

/// The part of `cmap` for all of Unicode, or else the one for its first 65 536 characters.
fn characters(cmap: &[u8]) -> Option<&[u8]> {
    let count = usize::from(u16_at(cmap, 2)?);
    let part = |wanted: u16| {
        (0..count).find_map(|i| {
            let system = u16_at(cmap, 4 + 8 * i)?;
            let part = cmap.get(u32_at(cmap, 8 + 8 * i)? as usize..)?;
            (matches!(system, 0 | 3) && u16_at(part, 0) == Some(wanted)).then_some(part)
        })
    };
    part(12).or_else(|| part(4))
}

impl<'a> TrueType<'a> {
    /// None: this is no TrueType font, or one of another kind.
    pub fn read(file: &'a [u8]) -> Option<TrueType<'a>> {
        let (head, hhea) = (table(file, b"head")?, table(file, b"hhea")?);
        let units = f32::from(u16_at(head, 18)?);
        let small_letters = table(file, b"OS/2").and_then(|t| i16_at(t, 86)).map_or(0.0, f32::from);
        (units > 0.0).then_some(TrueType {
            glyf: table(file, b"glyf")?,
            loca: table(file, b"loca")?,
            hmtx: table(file, b"hmtx")?,
            characters: characters(table(file, b"cmap")?)?,
            long_places: i16_at(head, 50)? != 0,
            units,
            ascent: f32::from(i16_at(hhea, 4)?),
            descent: -f32::from(i16_at(hhea, 6)?),
            small_letters,
            widths: usize::from(u16_at(hhea, 34)?),
        })
    }

    /// How far a line reaches above and below its baseline, for letters of `px` pixels.
    pub fn line(&self, px: i32) -> (i32, i32) {
        let scale = px as f32 / self.units;
        ((self.ascent * scale).round() as i32, (self.descent * scale).round() as i32)
    }

    /// The number of a character's shape; 0 is the one for characters that the font lacks.
    fn number(&self, character: u32) -> u32 {
        let d = self.characters;
        let found = if u16_at(d, 0) == Some(12) { in_groups(d, character) } else { in_segments(d, character) };
        found.unwrap_or(0)
    }

    /// The bytes of a shape; empty for a space.
    fn shape_bytes(&self, number: u32) -> Option<&'a [u8]> {
        let n = number as usize;
        let place = |n: usize| {
            if self.long_places {
                u32_at(self.loca, n.checked_mul(4)?).map(|at| at as usize)
            } else {
                u16_at(self.loca, n.checked_mul(2)?).map(|at| 2 * usize::from(at))
            }
        };
        self.glyf.get(place(n)?..place(n + 1)?)
    }

    /// A character's picture for letters of `px` pixels.
    pub fn shape(&self, px: i32, character: u32) -> Shape {
        let number = self.number(character);
        let scale = px as f32 / self.units;
        let width_at = 4 * (number as usize).min(self.widths.saturating_sub(1));
        let advance = (f32::from(u16_at(self.hmtx, width_at).unwrap_or(0)) * scale).round() as i32;
        let small = self.small_letters * scale;
        let stretch = if small >= 1.0 { small.round() / small } else { 1.0 };
        let mut outlines = Vec::new();
        self.outline(number, [scale, 0.0, 0.0, scale * stretch, 0.0, 0.0], 0, &mut outlines);
        Shape { advance, ..fill(&outlines) }
    }

    /// Adds a shape's outlines, moved by `to`: x' = to[0] x + to[2] y + to[4], y' = to[1] x + to[3] y + to[5].
    fn outline(&self, number: u32, to: [f32; 6], depth: u32, out: &mut Vec<Vec<Point>>) -> Option<()> {
        let d = self.shape_bytes(number)?;
        let count = i16_at(d, 0)?;
        if count >= 0 { simple(d, count as usize, to, out) } else { self.compound(d, to, depth, out) }
    }

    /// A shape made of others.
    fn compound(&self, d: &[u8], to: [f32; 6], depth: u32, out: &mut Vec<Vec<Point>>) -> Option<()> {
        const WORDS: u16 = 0x01;
        const PLACES: u16 = 0x02;
        const ONE_SCALE: u16 = 0x08;
        const MORE: u16 = 0x20;
        const TWO_SCALES: u16 = 0x40;
        const FOUR_SCALES: u16 = 0x80;
        let mut at = 10;
        loop {
            if depth >= DEPTH || out.len() > OUTLINES {
                return None;
            }
            let (flags, number) = (u16_at(d, at)?, u16_at(d, at + 2)?);
            at += 4;
            let (x, y) = if flags & WORDS != 0 {
                (f32::from(i16_at(d, at)?), f32::from(i16_at(d, at + 2)?))
            } else {
                let [x, y] = bytes::<2>(d, at)?;
                (f32::from(x as i8), f32::from(y as i8))
            };
            at += if flags & WORDS != 0 { 4 } else { 2 };
            // (Otherwise the two are points to be laid on each other, which these fonts do not use.)
            let (x, y) = if flags & PLACES != 0 { (x, y) } else { (0.0, 0.0) };
            let part = |i: usize| i16_at(d, at + 2 * i).map(|v| f32::from(v) / 16384.0);
            let m = if flags & ONE_SCALE != 0 {
                [part(0)?, 0.0, 0.0, part(0)?]
            } else if flags & TWO_SCALES != 0 {
                [part(0)?, 0.0, 0.0, part(1)?]
            } else if flags & FOUR_SCALES != 0 {
                [part(0)?, part(1)?, part(2)?, part(3)?]
            } else {
                [1.0, 0.0, 0.0, 1.0]
            };
            at += match flags & (ONE_SCALE | TWO_SCALES | FOUR_SCALES) {
                0 => 0,
                ONE_SCALE => 2,
                TWO_SCALES => 4,
                _ => 8,
            };
            let there = [
                to[0] * m[0] + to[2] * m[1],
                to[1] * m[0] + to[3] * m[1],
                to[0] * m[2] + to[2] * m[3],
                to[1] * m[2] + to[3] * m[3],
                to[0] * x + to[2] * y + to[4],
                to[1] * x + to[3] * y + to[5],
            ];
            self.outline(number.into(), there, depth + 1, out);
            if flags & MORE == 0 {
                return Some(());
            }
        }
    }
}

/// `cmap` format 12: groups of characters that follow each other, sorted.
fn in_groups(d: &[u8], character: u32) -> Option<u32> {
    let (mut from, mut to) = (0, u32_at(d, 12)? as usize);
    while from < to {
        let middle = (from + to) / 2;
        let at = 16 + 12 * middle;
        let (first, last) = (u32_at(d, at)?, u32_at(d, at + 4)?);
        if character < first {
            to = middle;
        } else if character > last {
            from = middle + 1;
        } else {
            return u32_at(d, at + 8)?.checked_add(character - first);
        }
    }
    None
}

/// `cmap` format 4: the same for the first 65 536, in four lists beside each other.
fn in_segments(d: &[u8], character: u32) -> Option<u32> {
    let character = u16::try_from(character).ok()?;
    let size = usize::from(u16_at(d, 6)?);
    let (lasts, firsts) = (14, 16 + size);
    let (steps, places) = (firsts + size, firsts + 2 * size);
    let i = (0..size).step_by(2).find(|&i| u16_at(d, lasts + i).is_some_and(|last| character <= last))?;
    let first = u16_at(d, firsts + i)?;
    if character < first {
        return None;
    }
    let (step, place) = (u16_at(d, steps + i)?, u16_at(d, places + i)?);
    let number = if place == 0 {
        character.wrapping_add(step)
    } else {
        match u16_at(d, places + i + usize::from(place) + 2 * usize::from(character - first))? {
            0 => 0,
            n => n.wrapping_add(step),
        }
    };
    Some(number.into())
}

/// A shape of its own: `count` closed outlines, each of points on the curve and points that bend it.
fn simple(d: &[u8], count: usize, to: [f32; 6], out: &mut Vec<Vec<Point>>) -> Option<()> {
    const ON: u8 = 0x01;
    const REPEAT: u8 = 0x08;
    if count == 0 {
        return Some(());
    }
    let last_of = |i: usize| u16_at(d, 10 + 2 * i).map(usize::from);
    let points = last_of(count - 1)? + 1;
    let mut at = 10 + 2 * count;
    at += 2 + usize::from(u16_at(d, at)?); // the instructions
    let mut flags = Vec::with_capacity(points);
    while flags.len() < points {
        let flag = *d.get(at)?;
        at += 1;
        let times = if flag & REPEAT == 0 {
            1
        } else {
            at += 1;
            1 + usize::from(*d.get(at - 1)?)
        };
        flags.extend(std::iter::repeat_n(flag, times));
    }
    let xs = steps(d, &mut at, &flags[..points], 0x02, 0x10)?;
    let ys = steps(d, &mut at, &flags[..points], 0x04, 0x20)?;
    let mut first = 0;
    for i in 0..count {
        let end = last_of(i)? + 1;
        let one: Vec<(Point, bool)> = (first..end.min(points))
            .map(|k| {
                let (x, y) = (xs[k], ys[k]);
                ((to[0] * x + to[2] * y + to[4], to[1] * x + to[3] * y + to[5]), flags[k] & ON != 0)
            })
            .collect();
        out.push(lines(&one));
        first = end;
    }
    Some(())
}

/// One coordinate of all points, each a step from the one before: a byte with its sign in the flags, or two bytes, or none.
fn steps(d: &[u8], at: &mut usize, flags: &[u8], short: u8, same: u8) -> Option<Vec<f32>> {
    let mut now = 0i32;
    flags
        .iter()
        .map(|flag| {
            match (flag & short != 0, flag & same != 0) {
                (true, plus) => {
                    let step = i32::from(*d.get(*at)?);
                    now += if plus { step } else { -step };
                    *at += 1;
                }
                (false, true) => {}
                (false, false) => {
                    now += i32::from(i16_at(d, *at)?);
                    *at += 2;
                }
            }
            Some(now as f32)
        })
        .collect()
}

/// The outline as lines. Between two points that bend it lies one on the curve that the file leaves out.
fn lines(points: &[(Point, bool)]) -> Vec<Point> {
    let middle = |a: Point, b: Point| ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
    let Some(&(first, first_on)) = points.first() else { return Vec::new() };
    let start = match points.iter().position(|p| p.1) {
        Some(i) => points[i].0,
        None => middle(first, points[points.len() - 1].0),
    };
    let from = points.iter().position(|p| p.1).map_or(0, |i| i + 1);
    let mut out = vec![start];
    let mut here = start;
    let mut bend: Option<Point> = None;
    let around = points[from..].iter().chain(&points[..from.min(points.len())]).copied();
    let close = (!first_on || from != 1).then_some((start, true));
    for (p, on) in around.chain(close) {
        match (bend, on) {
            (None, true) => {
                out.push(p);
                here = p;
            }
            (None, false) => bend = Some(p),
            (Some(b), true) => {
                curve(here, b, p, &mut out);
                here = p;
                bend = None;
            }
            (Some(b), false) => {
                let m = middle(b, p);
                curve(here, b, m, &mut out);
                here = m;
                bend = Some(p);
            }
        }
    }
    if let Some(b) = bend {
        curve(here, b, start, &mut out);
    }
    out
}

/// The curve from `a` to `c`, bent towards `b`, in as many lines as it takes to be [`NEAR`].
fn curve(a: Point, b: Point, c: Point, out: &mut Vec<Point>) {
    let away = (a.0 - 2.0 * b.0 + c.0).hypot(a.1 - 2.0 * b.1 + c.1) / 4.0;
    let parts = (away / NEAR).sqrt().ceil().clamp(1.0, 64.0) as i32;
    for i in 1..=parts {
        let t = i as f32 / parts as f32;
        let (u, v, w) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t);
        out.push((u * a.0 + v * b.0 + w * c.0, u * a.1 + v * b.1 + w * c.1));
    }
}

/// The picture inside the outlines: of each pixel, the part that is covered, exactly.
fn fill(outlines: &[Vec<Point>]) -> Shape {
    let all = || outlines.iter().flatten();
    let (left, right) = all().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.0), b.max(p.0)));
    let (bottom, top) = all().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.1), b.max(p.1)));
    let (left, right, bottom, top) =
        ((left + HAIR).floor(), (right - HAIR).ceil(), (bottom + HAIR).floor(), (top - HAIR).ceil());
    let (width, height) = ((right - left) as i32, (top - bottom) as i32);
    // (No outline, or a damaged one.)
    if !(1..=4096).contains(&width) || !(1..=4096).contains(&height) {
        return Shape::default();
    }
    // Of a line in a pixel, what lies to its right is covered: a part of that pixel, and all of those after it. So each pixel says how much
    // the cover changes there, and the sum from the left is the cover.
    let stride = width as usize + 1;
    let mut change = vec![0f32; stride * height as usize];
    let mut cuts: Vec<f32> = Vec::new();
    for outline in outlines {
        let next = outline.iter().cycle().skip(1);
        for (&a, &b) in outline.iter().zip(next) {
            let (a, b) = ((a.0 - left, top - a.1), (b.0 - left, top - b.1));
            if a.1 == b.1 {
                continue;
            }
            // Cut where it goes from one pixel into another.
            cuts.clear();
            cuts.extend([0.0, 1.0]);
            for (from, to) in [(a.0, b.0), (a.1, b.1)] {
                let (low, high) = (from.min(to).floor() as i32 + 1, from.max(to).ceil() as i32);
                cuts.extend((low..high).map(|whole| (whole as f32 - from) / (to - from)));
            }
            cuts.sort_unstable_by(f32::total_cmp);
            let at = |t: f32| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            for pair in cuts.windows(2) {
                let (p, q) = (at(pair[0]), at(pair[1]));
                let (x, y) = ((p.0 + q.0) / 2.0, (p.1 + q.1) / 2.0);
                let column = (x.floor() as i32).clamp(0, width - 1);
                let row = (y.floor() as i32).clamp(0, height - 1);
                let (tall, inside) = (q.1 - p.1, (x - column as f32).clamp(0.0, 1.0));
                let i = row as usize * stride + column as usize;
                change[i] += tall * (1.0 - inside);
                change[i + 1] += tall * inside;
            }
        }
    }
    let coverage = change
        .chunks(stride)
        .flat_map(|row| {
            row[..stride - 1].iter().scan(0f32, |sum, c| {
                *sum += c;
                Some(sum.abs().min(1.0))
            })
        })
        .collect();
    Shape { advance: 0, left: left as i32, top: top as i32, width, height, coverage }
}

#[cfg(test)]
mod tests;
