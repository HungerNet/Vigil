use super::*;

const FONTS: [&[u8]; 4] = [
    include_bytes!("../../../../../assets/fonts/Inter-Regular.ttf"),
    include_bytes!("../../../../../assets/fonts/Inter-Medium.ttf"),
    include_bytes!("../../../../../assets/fonts/Inter-SemiBold.ttf"),
    include_bytes!("../../../../../assets/fonts/InterDisplay-SemiBold.ttf"),
];

/// A Chinese character: Vigil's fonts have none.
const NOT_THERE: u32 = 0x4E00;

fn font() -> TrueType<'static> {
    TrueType::read(FONTS[0]).expect("a TrueType font")
}

fn ink(s: &Shape) -> f32 {
    s.coverage.iter().sum()
}

#[test]
fn a_square_covers_what_it_covers() {
    // From (0.5, 0) to (2.5, 2): half of the first and of the last column.
    let square = vec![(0.5, 0.0), (0.5, 2.0), (2.5, 2.0), (2.5, 0.0)];
    let s = fill(std::slice::from_ref(&square));
    assert_eq!((s.left, s.top, s.width, s.height), (0, 2, 3, 2));
    assert_eq!(s.coverage, [0.5, 1.0, 0.5, 0.5, 1.0, 0.5]);
    // The other way round it is the same, and one inside it the other way round is a hole.
    let hole: Vec<Point> = square.iter().rev().copied().collect();
    assert_eq!(fill(std::slice::from_ref(&hole)).coverage, s.coverage);
    assert!(ink(&fill(&[square, hole])) < 1e-6);
}

#[test]
fn slanted_lines_cover_half_of_what_they_cut() {
    let s = fill(&[vec![(0.0, 0.0), (0.0, 4.0), (4.0, 0.0)]]);
    assert_eq!((s.width, s.height), (4, 4));
    for (i, c) in s.coverage.iter().enumerate() {
        let (x, y) = (i % 4, i / 4);
        let wanted = if x < y {
            1.0
        } else if x == y {
            0.5
        } else {
            0.0
        };
        assert!((c - wanted).abs() < 1e-5, "{x} {y}: {c}");
    }
    assert!((ink(&s) - 8.0).abs() < 1e-4);
}

/// Three quarters of a circle's radius away from its middle: the area is a circle's.
#[test]
fn curves_are_near_enough() {
    // Eight points that bend, none on the curve: TrueType's circle.
    let r = 20.0f32;
    let k = r / (std::f32::consts::PI / 8.0).cos();
    let round: Vec<(Point, bool)> = (0..8)
        .map(|i| (i as f32 + 0.5) * std::f32::consts::FRAC_PI_4)
        .map(|a| ((25.0 + k * a.cos(), 25.0 + k * a.sin()), false))
        .collect();
    let area = std::f32::consts::PI * r * r;
    assert!((ink(&fill(&[lines(&round)])) - area).abs() < 0.01 * area);
}

#[test]
fn the_fonts_have_what_the_interface_says() {
    for data in FONTS {
        let f = TrueType::read(data).expect("a TrueType font");
        assert_eq!(f.line(16), (16, 4), "1984 and 494 of 2048");
        let missing = f.shape(16, NOT_THERE);
        for c in "ABCXYZabcxyz0189.,:;!?%()[]/\\'\"+-=<>|_#&@*~·…–—×→←✓Äéñß".chars() {
            let s = f.shape(16, c.into());
            assert!(s.advance > 0 && s.width > 0 && ink(&s) > 0.5, "{c}");
            assert_eq!(s.coverage.len(), (s.width * s.height) as usize, "{c}");
            assert_ne!(s, missing, "{c} is not in the font");
        }
        let space = f.shape(16, 32);
        assert!(space.advance > 2 && space.width == 0 && space.coverage.is_empty());
        // Letters stand on the line; the small ones have a whole number of pixels.
        for c in "xzvw".chars() {
            let s = f.shape(13, c.into());
            assert_eq!((s.top, s.height), (7, 7), "{c}: 13 pixels, small letters of 7.1");
        }
        // A letter with a mark above it is the letter and the mark.
        let (plain, marked) = (f.shape(32, 'e'.into()), f.shape(32, 'é'.into()));
        assert!(marked.top > plain.top && ink(&marked) > ink(&plain) + 5.0);
        assert!((marked.advance - plain.advance).abs() <= 1);
    }
}

/// Cut anywhere, or with any byte changed, a font is refused or has odd characters: no panic, no endless work.
#[test]
fn a_damaged_font_does_no_harm() {
    let whole = FONTS[0];
    for part in [0, 1, 11, 12, 60, 300, whole.len() / 3, whole.len() / 2, whole.len() - 1] {
        if let Some(f) = TrueType::read(&whole[..part]) {
            f.shape(16, 'g'.into());
        }
    }
    let mut seed = 7u32;
    let mut data = whole.to_vec();
    let places: Vec<usize> = (0..400)
        .map(|_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            seed as usize % whole.len()
        })
        .chain(12..300)
        .collect();
    for at in places {
        data[at] ^= 0xFF;
        if let Some(f) = TrueType::read(&data) {
            for c in ['g', 'é', '…'] {
                let s = f.shape(16, c.into());
                assert_eq!(s.coverage.len(), (s.width * s.height) as usize);
            }
        }
        data[at] ^= 0xFF;
    }
    let f = font();
    assert_eq!(f.shape(16, u32::MAX), f.shape(16, NOT_THERE), "no such character");
}
