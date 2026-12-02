//! The preview's PNG writer (`writePng` in tools/preview): RGB, stored deflate blocks, GL rows
//! flipped to top-down.

fn crc32(d: &[u8], mut c: u32) -> u32 {
    let mut table = [0u32; 256];
    for (i, t) in table.iter_mut().enumerate() {
        let mut k = i as u32;
        for _ in 0..8 {
            k = if k & 1 != 0 { 0xEDB8_8320 ^ (k >> 1) } else { k >> 1 };
        }
        *t = k;
    }
    for &b in d {
        c = table[((c ^ u32::from(b)) & 0xFF) as usize] ^ (c >> 8);
    }
    c
}

/// A PNG of `rgba` (bottom-up rows, as `glReadPixels` returns them).
pub fn encode(w: usize, h: usize, rgba: &[u8]) -> Vec<u8> {
    let mut raw = Vec::with_capacity((w * 3 + 1) * h);
    for y in (0..h).rev() {
        raw.push(0);
        for x in 0..w {
            let p = &rgba[(y * w + x) * 4..];
            raw.extend_from_slice(&p[..3]);
        }
    }
    let mut z = vec![0x78u8, 0x01];
    let (mut a, mut b) = (1u32, 0u32);
    for &c in &raw {
        a = (a + u32::from(c)) % 65521;
        b = (b + a) % 65521;
    }
    let mut off = 0;
    while off < raw.len() {
        let n = (raw.len() - off).min(65535);
        z.push(u8::from(off + n >= raw.len()));
        z.extend_from_slice(&(n as u16).to_le_bytes());
        z.extend_from_slice(&(!(n as u16)).to_le_bytes());
        z.extend_from_slice(&raw[off..off + n]);
        off += n;
    }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());
    let mut out = vec![137u8, 80, 78, 71, 13, 10, 26, 10];
    let mut chunk = |ty: &[u8; 4], data: &[u8]| {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut td = ty.to_vec();
        td.extend_from_slice(data);
        out.extend_from_slice(&td);
        out.extend_from_slice(&(crc32(&td, 0xFFFF_FFFF) ^ 0xFFFF_FFFF).to_be_bytes());
    };
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&(w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(b"IHDR", &ihdr);
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    out
}
