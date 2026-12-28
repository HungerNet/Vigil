//! Writes a picture as a PNG file (RGB, compressed).

use crate::zip::deflated;

/// The checksum at the end of a zlib stream.
fn adler(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for part in bytes.chunks(5552) {
        for &c in part {
            a += u32::from(c);
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    b << 16 | a
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let from = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = crate::zip::crc(&out[from..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

/// `rgba`: rows from the top, four bytes each pixel; what is see-through is not kept. `None`: not that many pixels.
pub fn png(w: usize, h: usize, rgba: &[u8]) -> Option<Vec<u8>> {
    if w == 0 || h == 0 || rgba.len() != w.checked_mul(h)?.checked_mul(4)? {
        return None;
    }
    let row_of = |y: usize| rgba[y * w * 4..(y + 1) * w * 4].chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]);
    let mut raw = Vec::with_capacity((w * 3 + 1) * h);
    let mut above = vec![0u8; w * 3];
    for y in 0..h {
        let row: Vec<u8> = row_of(y).collect();
        // Each byte less the one above it, or less the one before it: whichever is smaller compresses better.
        let up = || row.iter().zip(&above).map(|(a, b)| a.wrapping_sub(*b));
        let left = || (0..row.len()).map(|i| row[i].wrapping_sub(if i < 3 { 0 } else { row[i - 3] }));
        let size = |b: u8| u64::from((b as i8).unsigned_abs());
        if up().map(size).sum::<u64>() <= left().map(size).sum::<u64>() {
            raw.push(2);
            raw.extend(up());
        } else {
            raw.push(1);
            raw.extend(left());
        }
        above = row;
    }
    let mut z = vec![0x78u8, 0x01];
    z.extend(deflated(&raw));
    z.extend_from_slice(&adler(&raw).to_be_bytes());
    let mut out = vec![137u8, 80, 78, 71, 13, 10, 26, 10];
    let mut head = Vec::new();
    head.extend_from_slice(&u32::try_from(w).ok()?.to_be_bytes());
    head.extend_from_slice(&u32::try_from(h).ok()?.to_be_bytes());
    head.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &head);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_of_one_colour_is_small() {
        assert_eq!(adler(b"Wikipedia"), 0x11E6_0398);
        let pixels: Vec<u8> = (0..320 * 200).flat_map(|_| [20, 30, 40, 255]).collect();
        let p = png(320, 200, &pixels).unwrap();
        assert!(p.starts_with(&[137, 80, 78, 71]) && p.len() < 3000, "{}", p.len());
        assert_eq!((&p[16..20], &p[20..24]), (&320u32.to_be_bytes()[..], &200u32.to_be_bytes()[..]));
        assert!(png(2, 2, &[0; 15]).is_none());
        assert!(png(usize::MAX, 2, &[]).is_none());
    }
}
