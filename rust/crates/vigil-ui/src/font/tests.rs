use super::*;

/// What Vigil's pages say, and more.
const TEXT: &str =
    "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789 .,:;!?%()[]{}/\\'\"+-=<>|_#&@*~·…–—×°±Äéñßø";
const SIZES: [i32; 14] = [10, 11, 12, 13, 14, 15, 16, 18, 20, 24, 28, 32, 42, 64];

fn font(own: bool, face: Face, px: i32) -> (Fonts, Font) {
    let mut fonts = if own { Fonts::without_the_system() } else { Fonts::new() };
    let font = fonts.faces().font(face, px);
    (fonts, font)
}

/// Vigil's own reader beside GDI: each character as wide within a pixel, and in the same place. GDI moves lines onto whole pixels, so
/// the two are never the same picture.
#[test]
fn text_is_where_windows_would_have_it() {
    let mut most = 0;
    for face in [Face::Regular, Face::Medium, Face::SemiBold, Face::Display] {
        for px in SIZES {
            // (The font last: it goes before what it was made with.)
            let (_gdi, theirs) = font(false, face, px);
            let (_own, ours) = font(true, face, px);
            assert_eq!(theirs.line(), ours.line(), "{face:?} {px}");
            let (mut wide, mut their_wide) = (0, 0);
            for c in TEXT.chars() {
                let (a, b) = (theirs.shape(c.into()), ours.shape(c.into()));
                let near = |x: i32, y: i32, by: i32| {
                    assert!((x - y).abs() <= by, "{face:?} {px} {c}: {a:?}\n{b:?}");
                };
                near(a.advance, b.advance, 1);
                if a.coverage.is_empty() || b.coverage.is_empty() {
                    assert_eq!(a.coverage.len(), b.coverage.len(), "{face:?} {px} {c}");
                    continue;
                }
                near(a.left, b.left, 1);
                near(a.top, b.top, 1);
                near(a.left + a.width, b.left + b.width, 2);
                near(a.top - a.height, b.top - b.height, 1);
                wide += b.advance;
                their_wide += a.advance;
            }
            most = most.max((wide - their_wide).abs() * 100 / their_wide);
        }
    }
    assert!(most <= 5, "a long text is {most} % wider or narrower");
}

/// The same questions with the same kind of answers, whoever draws.
#[test]
fn measuring_works_without_windows() {
    let mut fonts = Fonts::without_the_system();
    assert!(fonts.initialize());
    let s = type_::BODY;
    assert_eq!(fonts.width(&s, ""), 0.0);
    let (short, long) = (fonts.width(&s, "KillAura"), fonts.width(&s, "KillAura, 87 %"));
    assert!(short > 30.0 && long > short + 20.0);
    assert!(fonts.line_height(&s) > 14.0 && fonts.ascent(&s) > 11.0);
    let cut = fonts.ellipsize(&s, "Hit from 3.9 blocks. 3.0 is the most vanilla allows.", 100.0);
    assert!(cut.ends_with('…') && fonts.width(&s, &cut) <= 100.0, "{cut}");
    let digits = fonts.width(&type_::NUMERIC, "111");
    assert_eq!(digits, fonts.width(&type_::NUMERIC, "888"), "numbers stand below each other");
}
