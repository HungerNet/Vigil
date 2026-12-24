//! The highlight in a game whose world Vigil cannot draw into (1.21.11): the runtime finds where the suspects are on the screen
//! (`game/modern/highlight.rs`), and the interface draws the box and the marker there, below everything else of its own.

use crate::wire::{Bad, Reader, Writer};
use vigil_ui::gfx::{Color, Point, Renderer};

/// One suspect. Places are parts of the screen: (0, 0) is its upper left corner, (1, 1) the lower right one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Marked {
    /// The box's edges: from, to.
    pub edges: Vec<[f32; 4]>,
    /// Its outline, to be filled.
    pub outline: Vec<[f32; 2]>,
    /// The marker's middle and the size of one of its units, as a part of the screen's height.
    pub marker: Option<[f32; 3]>,
    /// How strongly the outline is filled.
    pub fill: f32,
    /// The lines, in pixels.
    pub width: f32,
    /// The box's colour, the ring's and that of the verdict: 0xRRGGBB.
    pub colors: [i32; 3],
    /// 0 none, 1 elevated, 2 high, 3 critical.
    pub tier: i32,
    /// 0..100.
    pub confidence: f32,
    pub confirmed: bool,
}

/// At most so many are drawn.
pub const MOST: usize = 64;

pub fn encode(all: &[Marked]) -> Vec<u8> {
    let mut w = Writer::new();
    let floats = |of: &[f32]| of.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
    for m in all.iter().take(MOST) {
        w.bytes(&floats(m.edges.as_flattened())).bytes(&floats(m.outline.as_flattened()));
        w.bytes(&floats(m.marker.as_ref().map_or(&[], |k| k)));
        w.bytes(&floats(&[m.fill, m.width, m.confidence]));
        w.i32(m.colors[0]).i32(m.colors[1]).i32(m.colors[2]).i32(m.tier).bool(m.confirmed);
    }
    w.finish()
}

/// `N` numbers at a time, all of them finite.
fn floats<const N: usize>(bytes: &[u8]) -> Result<Vec<[f32; N]>, Bad> {
    if bytes.len() % (4 * N) != 0 {
        return Err(Bad);
    }
    let one = |b: &[u8]| f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    let all: Vec<[f32; N]> =
        bytes.chunks_exact(4 * N).map(|b| std::array::from_fn(|k| one(&b[4 * k..4 * k + 4]))).collect();
    if all.as_flattened().iter().all(|v| v.is_finite()) { Ok(all) } else { Err(Bad) }
}

pub fn decode(record: &[u8]) -> Result<Vec<Marked>, Bad> {
    let (mut r, mut all) = (Reader::new(record), Vec::new());
    while !r.done() && all.len() < MOST {
        let edges = floats(r.bytes()?)?;
        let outline = floats(r.bytes()?)?;
        let marker = floats(r.bytes()?)?.first().copied();
        let &[[fill, width, confidence]] = floats(r.bytes()?)?.as_slice() else { return Err(Bad) };
        let colors = [r.i32()?, r.i32()?, r.i32()?];
        let (tier, confirmed) = (r.i32()?, r.bool()?);
        all.push(Marked { edges, outline, marker, fill, width, colors, tier, confidence, confirmed });
    }
    Ok(all)
}

pub fn draw(r: &mut Renderer, all: &[Marked]) {
    let (w, h, px) = (r.width(), r.height(), 1.0 / r.scale());
    let at = |[x, y]: [f32; 2]| Point { x: x * w, y: y * h };
    for m in all {
        let [color, ring, verdict] = m.colors.map(|c| Color::rgb(c as u32));
        if m.fill > 0.0 && m.outline.len() > 2 {
            let outline: Vec<Point> = m.outline.iter().map(|p| at(*p)).collect();
            r.polygon(&outline, color.with_alpha(m.fill.min(1.0)));
        }
        for &[x0, y0, x1, y1] in &m.edges {
            r.line(x0 * w, y0 * h, x1 * w, y1 * h, m.width.clamp(1.0, 10.0) * px, color, true);
        }
        if let Some([x, y, unit]) = m.marker {
            marker(r, at([x, y]), unit * h, m, ring, verdict);
        }
    }
}

/// The marker above the head, as 1.8.9 has it in the world (`game/world_render/draw.rs`, `draw_marker`), in its units.
fn marker(r: &mut Renderer, c: Point, u: f32, m: &Marked, ring: Color, verdict: Color) {
    const WHOLE: f32 = std::f32::consts::TAU;
    let at = |x: f32, y: f32| Point { x: c.x + x * u, y: c.y + y * u };
    r.circle(c.x, c.y, 10.5 * u, Color::hex(0, 0.45));
    r.ring(c.x, c.y, 8.5 * u, 1.6 * u, Color::hex(0xFF_FFFF, 0.22));
    if m.confidence >= 1.0 {
        r.arc(c.x, c.y, 8.5 * u, 2.6 * u, 0.0, WHOLE * (m.confidence / 100.0).min(1.0), ring.with_alpha(0.95), false);
    }
    if m.confirmed {
        r.circle(c.x, c.y, 5.2 * u, verdict);
        for y in [-2.4, 2.4] {
            let (a, b) = (at(-2.4, y), at(2.4, -y));
            r.line(a.x, a.y, b.x, b.y, 1.1 * u, Color::rgb(0xFF_FFFF), true);
        }
    } else if m.tier >= 3 {
        r.polygon(&[at(0.0, -5.2), at(5.0, 3.8), at(-5.0, 3.8)], ring);
        for (top, bottom) in [(-2.2, 1.0), (1.8, 3.0)] {
            let stroke = [at(-0.7, top), at(0.7, top), at(0.7, bottom), at(-0.7, bottom)];
            r.polygon(&stroke, Color::hex(0, 0.85));
        }
    } else if m.tier == 2 {
        r.polygon(&[at(0.0, -4.6), at(4.6, 0.0), at(0.0, 4.6), at(-4.6, 0.0)], ring);
    } else if m.tier == 1 {
        r.polyline(&[at(0.0, -4.4), at(4.4, 0.0), at(0.0, 4.4), at(-4.4, 0.0)], 1.1 * u, ring, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_say_what_was_marked_and_bad_ones_are_refused() {
        let one = Marked {
            edges: vec![[0.1, 0.2, 0.3, 0.4], [0.5, 0.6, 0.7, 0.8]],
            outline: vec![[0.1, 0.2], [0.3, 0.4], [0.5, 0.0]],
            marker: Some([0.5, 0.25, 0.001]),
            fill: 0.1,
            width: 2.0,
            colors: [0xFF_0000, 0x00_FF00, 0x00_00FF],
            tier: 3,
            confidence: 91.5,
            confirmed: true,
        };
        let all = [one.clone(), Marked { marker: None, outline: vec![], ..one.clone() }];
        let record = encode(&all);
        assert_eq!(decode(&record).unwrap(), all);
        assert!(decode(&[]).unwrap().is_empty());
        for cut in [1, 7, record.len() / 2, record.len() - 1] {
            assert_eq!(decode(&record[..cut]), Err(Bad), "{cut}");
        }
        let nowhere = [Marked { marker: Some([f32::NAN, 0.0, 0.0]), ..one.clone() }];
        assert_eq!(decode(&encode(&nowhere)), Err(Bad));
        assert_eq!(decode(&encode(&vec![one; 2 * MOST])).unwrap().len(), MOST);
    }
}
