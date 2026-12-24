//! Text through GDI, Windows' own: it runs the fonts' instructions for whole pixels, which makes small text sharper than
//! `truetype` draws it.

use super::Face;
use crate::sys::{self, Handle};
use crate::truetype::Shape;

/// The faces, registered for this process alone.
#[derive(Debug)]
pub struct Gdi {
    dc: Handle,
    registered: Vec<Handle>,
}

/// A face at one size.
#[derive(Debug)]
pub struct Font {
    dc: Handle,
    font: Handle,
}

impl Drop for Gdi {
    fn drop(&mut self) {
        for &h in &self.registered {
            sys::RemoveFontMemResourceEx(h);
        }
        if self.dc != 0 {
            sys::DeleteDC(self.dc);
        }
    }
}

impl Drop for Font {
    fn drop(&mut self) {
        if self.font != 0 {
            sys::DeleteObject(self.font);
        }
    }
}

fn eq_ignore_case(a: &[u16], b: &str) -> bool {
    let b: Vec<u16> = b.encode_utf16().collect();
    a.len() == b.len()
        && a.iter().zip(&b).all(|(&x, &y)| {
            let l = |c: u16| if (u16::from(b'A')..=u16::from(b'Z')).contains(&c) { c + 32 } else { c };
            l(x) == l(y)
        })
}

impl Gdi {
    pub fn new(files: &[&'static [u8]]) -> Gdi {
        let registered = files.iter().map(|data| sys::add_font_mem(data)).filter(|&h| h != 0).collect();
        Gdi { dc: sys::CreateCompatibleDC(0), registered }
    }

    pub fn has_fonts(&self) -> bool {
        !self.registered.is_empty()
    }

    /// (It must not outlive this.)
    pub fn font(&self, face: Face, px: i32) -> Font {
        Font { dc: self.dc, font: self.create(face, px) }
    }

    fn create(&self, face: Face, px: i32) -> Handle {
        let c: &[(&str, i32)] = match face {
            Face::Regular => &[("Inter", sys::FW_NORMAL), ("Segoe UI", sys::FW_NORMAL)],
            Face::Medium => &[
                ("Inter Medium", sys::FW_DONTCARE),
                ("Inter", sys::FW_MEDIUM),
                ("Segoe UI Semibold", sys::FW_DONTCARE),
            ],
            Face::SemiBold => &[
                ("Inter SemiBold", sys::FW_DONTCARE),
                ("Inter", sys::FW_SEMIBOLD),
                ("Segoe UI Semibold", sys::FW_DONTCARE),
            ],
            Face::Display => &[
                ("Inter Display SemiBold", sys::FW_DONTCARE),
                ("Inter Display", sys::FW_SEMIBOLD),
                ("Inter SemiBold", sys::FW_DONTCARE),
                ("Segoe UI Semibold", sys::FW_DONTCARE),
            ],
            Face::Mono => &[("Cascadia Mono", sys::FW_NORMAL), ("Consolas", sys::FW_NORMAL)],
        };
        for &(name, weight) in c {
            let f = sys::create_font(px, weight, sys::OUT_TT_ONLY_PRECIS, name);
            if f == 0 {
                continue;
            }
            let old = sys::SelectObject(self.dc, f);
            let got = sys::text_face(self.dc);
            sys::SelectObject(self.dc, old);
            if eq_ignore_case(&got, name) {
                return f;
            }
            sys::DeleteObject(f);
        }
        sys::create_font(px, sys::FW_NORMAL, sys::OUT_DEFAULT_PRECIS, "Segoe UI")
    }
}

impl Font {
    /// How far a line reaches above and below its baseline.
    pub fn line(&self) -> (i32, i32) {
        let tm = self.selected(sys::text_metrics);
        (tm.tmAscent, tm.tmDescent)
    }

    /// Pairs of characters that stand closer together or further apart, and by how much.
    pub fn kerning(&self) -> impl Iterator<Item = ((u32, u32), i32)> + use<> {
        self.selected(sys::kerning_pairs).into_iter().map(|p| ((u32::from(p.first), u32::from(p.second)), p.amount))
    }

    pub fn shape(&self, character: u32) -> Shape {
        let (gm, bits) = self.selected(|dc| sys::glyph_gray8(dc, character));
        let advance = i32::from(gm.cell_inc_x);
        let Some(bits) = bits else { return Shape { advance, ..Shape::default() } };
        let (width, height) = (gm.black_box_x as usize, gm.black_box_y as usize);
        let pitch = (width + 3) & !3;
        let rows = bits.chunks(pitch.max(1)).take(height);
        Shape {
            advance,
            left: gm.origin_x,
            top: gm.origin_y,
            width: width as i32,
            height: height as i32,
            coverage: rows.flat_map(|row| &row[..width]).map(|&c| f32::from(c) / 64.0).collect(),
        }
    }

    fn selected<T>(&self, f: impl FnOnce(Handle) -> T) -> T {
        let old = sys::SelectObject(self.dc, self.font);
        let out = f(self.dc);
        sys::SelectObject(self.dc, old);
        out
    }
}
