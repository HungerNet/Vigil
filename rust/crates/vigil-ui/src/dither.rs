//! Colours that change slowly over a large area, without bands. The screen has 256 steps of brightness, and a dark theme's background goes
//! through a dozen of them from top to bottom: each would be a stripe as high as a line of cards. So each pixel between two steps gets
//! one or the other, as often as it is near it, and the eye sees the colour between them.
//!
//! It is a picture that is drawn as any other: every way in which Vigil draws can show it.

use crate::draw::TextureId;
use crate::gfx::Color;

/// The picture repeats after so many columns.
pub const TILE: usize = 64;
/// The side of the grain's square.
pub const GRAIN: usize = 256;

/// What the renderer keeps of it.
#[derive(Debug, Default)]
pub struct Dither {
    /// The last background: its rows and colours, and its picture.
    pub sheet: Option<([u32; 7], TextureId)>,
    pub grain: Option<TextureId>,
}

/// From 0 to 1, spread evenly over neighbours in both directions.
fn threshold(x: usize, y: usize) -> f32 {
    // (49 has no divisor in common with 64: each value comes once in a row, and the row goes on where it began.)
    let t = (x * 49 % TILE) as f32 / TILE as f32 + (y as f32 * 0.569_840_3).fract() + 0.5 / TILE as f32;
    t.fract()
}

/// `TILE` by `rows` pixels that go from `top` to `bottom`.
pub fn sheet(rows: usize, top: &Color, bottom: &Color) -> Vec<u8> {
    let mut out = Vec::with_capacity(rows * TILE * 4);
    for y in 0..rows {
        let c = top.mix(bottom, (y as f32 + 0.5) / rows as f32);
        let level = [c.r, c.g, c.b].map(|v| v.clamp(0.0, 1.0) * 255.0);
        for x in 0..TILE {
            let t = threshold(x, y);
            out.extend(level.map(|v| (v + t).min(255.0) as u8));
            out.push(255);
        }
    }
    out
}

/// `GRAIN` by `GRAIN` pixels, white and black, that change what is below them by two steps at the most.
pub fn grain() -> Vec<u8> {
    let mut state = 0x2545_F491u32;
    let mut out = Vec::with_capacity(GRAIN * GRAIN * 4);
    for _ in 0..GRAIN * GRAIN {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        let step = (state >> 16) % 5; // 0 and 1: darker; 2: as it is; 3 and 4: brighter
        let side = if step > 2 { 255 } else { 0 };
        out.extend([side, side, side, step.abs_diff(2) as u8]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slow_change_has_no_bands() {
        // Midnight's background on a usual screen: the blue goes through 11 steps.
        let (top, bottom) = (Color::rgb(0x13_1722), Color::rgb(0x0E_1117));
        let rows = 900;
        let picture = sheet(rows, &top, &bottom);
        let row = |y: usize| picture[y * TILE * 4..(y + 1) * TILE * 4].chunks_exact(4).map(|p| f32::from(p[2]));
        let mean = |y: usize| row(y).sum::<f32>() / TILE as f32;
        for y in 0..rows {
            let wanted = 34.0 + (23.0 - 34.0) * (y as f32 + 0.5) / rows as f32;
            assert!((mean(y) - wanted).abs() < 0.03, "row {y}: {} for {wanted}", mean(y));
            assert!(row(y).all(|v| (v - wanted).abs() < 1.0), "row {y}");
        }
        // Without it a row and the next would be a whole step apart, eleven times.
        assert!((1..rows).all(|y| (mean(y) - mean(y - 1)).abs() < 0.06));
    }

    #[test]
    fn one_colour_stays_one_colour() {
        let c = Color::rgb(0x40_80C0);
        assert!(sheet(40, &c, &c).chunks_exact(4).all(|p| p == [0x40, 0x80, 0xC0, 255]));
    }

    #[test]
    fn the_grain_is_faint_and_leaves_the_brightness() {
        let g = grain();
        assert!(g.chunks_exact(4).all(|p| p[3] <= 2 && (p[0] == 0 || p[0] == 255)));
        let sum: i64 = g.chunks_exact(4).map(|p| i64::from(p[3]) * if p[0] == 0 { -1 } else { 1 }).sum();
        assert!(sum.unsigned_abs() < (GRAIN * GRAIN / 50) as u64, "{sum}");
    }
}
