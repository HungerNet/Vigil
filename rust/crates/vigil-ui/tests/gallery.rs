//! The gallery's scene language and the PNG writer, on every machine (no window, no OpenGL;
//! P7B_PLAN.md V4, V7): every committed scene parses; every hostile scene of
//! tests/fixtures/ui/hostile-scenes.txt is refused with a message (never a panic); the PNG writer
//! produces a valid image whose pixels are the input's, rows flipped to top-down.

mod common;

use common::{fixture, repo};
use vigil_ui::gallery::Scene;
use vigil_ui::png;

#[test]
fn every_committed_scene_parses() {
    let dir = repo().join("tests/fixtures/ui/gallery");
    let mut names = Vec::new();
    for e in std::fs::read_dir(&dir).unwrap() {
        let path = e.unwrap().path();
        if path.extension().is_some_and(|x| x == "scene") {
            let text = std::fs::read_to_string(&path).unwrap();
            let scene = Scene::parse(&text).unwrap_or_else(|err| panic!("{}: {err}", path.display()));
            assert!(scene.w > 0 && scene.h > 0 && !scene.captures.is_empty(), "{}", path.display());
            names.push(path.file_stem().unwrap().to_string_lossy().into_owned());
        }
    }
    names.sort();
    // The scenes P7B_PLAN.md §3.2 names, and `lowfps` (springs at 25 fps, where their sub-steps differ from 60 fps).
    for want in
        ["backdrop", "controls", "icons", "interaction", "lowfps", "motion", "primitives", "scroll", "text", "themes"]
    {
        assert!(names.iter().any(|n| n == want), "missing scene {want} (have {names:?})");
    }
}

/// The hostile scenes, split on `=====` lines; `#>` lines are notes of the file.
fn hostile_scenes() -> Vec<String> {
    let text = fixture("tests/fixtures/ui/hostile-scenes.txt");
    let mut out = vec![String::new()];
    for line in text.lines() {
        if line == "=====" {
            out.push(String::new());
        } else if !line.starts_with("#>") {
            let last = out.last_mut().unwrap();
            last.push_str(line);
            last.push('\n');
        }
    }
    out.remove(0); // the notes before the first separator
    out
}

#[test]
fn hostile_scenes_are_refused_with_a_message() {
    let scenes = hostile_scenes();
    assert!(scenes.len() >= 40, "only {} hostile scenes", scenes.len());
    for s in &scenes {
        match Scene::parse(s) {
            Ok(_) => panic!("accepted a hostile scene:\n{s}"),
            Err(m) => assert!(!m.is_empty(), "refused without a message:\n{s}"),
        }
    }
    // Text that cannot come from a file read as UTF-8 by the C++ side, refused here too.
    for s in ["size 10 10\ntext Body 1 2 left 0 text \"\\xff\"\n", "size 10 10\nrect \u{fffd} 1 2 3 accent\n"] {
        assert!(Scene::parse(s).is_err(), "accepted:\n{s}");
    }
}

/// The stored-deflate PNG decoded: (width, height, RGB rows top-down).
fn decode(png_bytes: &[u8]) -> (usize, usize, Vec<u8>) {
    assert_eq!(&png_bytes[..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
    let (mut w, mut h, mut idat) = (0, 0, Vec::new());
    let mut at = 8;
    while at < png_bytes.len() {
        let len = u32::from_be_bytes(png_bytes[at..at + 4].try_into().unwrap()) as usize;
        let ty = &png_bytes[at + 4..at + 8];
        let data = &png_bytes[at + 8..at + 8 + len];
        let crc = u32::from_be_bytes(png_bytes[at + 8 + len..at + 12 + len].try_into().unwrap());
        assert_eq!(crc, crc32(&png_bytes[at + 4..at + 8 + len]), "chunk CRC");
        match ty {
            b"IHDR" => {
                w = u32::from_be_bytes(data[0..4].try_into().unwrap()) as usize;
                h = u32::from_be_bytes(data[4..8].try_into().unwrap()) as usize;
                assert_eq!(&data[8..], &[8, 2, 0, 0, 0]);
            }
            b"IDAT" => idat.extend_from_slice(data),
            b"IEND" => {}
            other => panic!("unexpected chunk {other:?}"),
        }
        at += 12 + len;
    }
    // zlib header, stored blocks, Adler-32.
    assert_eq!(&idat[..2], &[0x78, 0x01]);
    let (mut raw, mut p) = (Vec::new(), 2);
    loop {
        let last = idat[p] & 1;
        let n = u16::from_le_bytes([idat[p + 1], idat[p + 2]]) as usize;
        assert_eq!(!u16::from_le_bytes([idat[p + 3], idat[p + 4]]) as usize, n);
        raw.extend_from_slice(&idat[p + 5..p + 5 + n]);
        p += 5 + n;
        if last == 1 {
            break;
        }
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &c in &raw {
        a = (a + u32::from(c)) % 65521;
        b = (b + a) % 65521;
    }
    assert_eq!(u32::from_be_bytes(idat[p..p + 4].try_into().unwrap()), (b << 16) | a, "Adler-32");
    let mut rgb = Vec::new();
    for row in raw.chunks(w * 3 + 1) {
        assert_eq!(row[0], 0, "filter type");
        rgb.extend_from_slice(&row[1..]);
    }
    assert_eq!(rgb.len(), w * h * 3);
    (w, h, rgb)
}

fn crc32(d: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in d {
        c ^= u32::from(b);
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    c ^ 0xFFFF_FFFF
}

#[test]
fn png_writer_round_trips() {
    // 300 × 120: more than one stored block (65 535 bytes) of rows.
    for (w, h) in [(1usize, 1usize), (7, 3), (300, 120)] {
        let rgba: Vec<u8> = (0..w * h * 4).map(|i| (i * 7 + i / 13) as u8).collect();
        let (dw, dh, rgb) = decode(&png::encode(w, h, &rgba));
        assert_eq!((dw, dh), (w, h));
        for y in 0..h {
            for x in 0..w {
                let src = &rgba[((h - 1 - y) * w + x) * 4..][..3]; // GL rows are bottom-up
                assert_eq!(&rgb[(y * w + x) * 3..][..3], src, "pixel {x},{y} of {w}x{h}");
            }
        }
    }
}
