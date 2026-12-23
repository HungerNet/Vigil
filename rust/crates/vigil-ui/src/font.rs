//! `src/ui/font.*` (removed at the P8 completion): typography. Embedded Inter (SIL OFL, the same files the C++ build embeds as RCDATA)
//! registered from memory and rasterized through GDI glyph outlines into grayscale atlases at exact
//! device-pixel sizes, so text stays crisp at every UI scale.

use crate::cpp::{clampf, maxf};
use crate::draw::{Format, TextureId};
use crate::gfx::{Color, Renderer};
use crate::sys::{self, Handle};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Face {
    Regular,
    Medium,
    SemiBold,
    Display,
    Mono,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    pub face: Face,
    pub size: f32,
    pub tracking: f32,
    pub tabular: bool,
}

const fn ts(face: Face, size: f32, tracking: f32, tabular: bool) -> TextStyle {
    TextStyle { face, size, tracking, tabular }
}

/// The type scale.
pub mod type_ {
    use super::{Face, TextStyle, ts};
    pub const OVERLINE: TextStyle = ts(Face::SemiBold, 10.5, 0.8, false);
    pub const CAPTION: TextStyle = ts(Face::Medium, 11.0, 0.0, false);
    pub const SMALL: TextStyle = ts(Face::Regular, 12.0, 0.0, false);
    pub const SMALL_STRONG: TextStyle = ts(Face::Medium, 12.0, 0.0, false);
    pub const BODY: TextStyle = ts(Face::Regular, 13.0, 0.0, false);
    pub const BODY_STRONG: TextStyle = ts(Face::Medium, 13.0, 0.0, false);
    pub const LABEL: TextStyle = ts(Face::Medium, 14.0, 0.0, false);
    pub const TITLE: TextStyle = ts(Face::SemiBold, 16.0, 0.0, false);
    pub const HEADING: TextStyle = ts(Face::Display, 24.0, -0.3, false);
    pub const HERO: TextStyle = ts(Face::Display, 32.0, -0.6, false);
    pub const METRIC: TextStyle = ts(Face::Display, 28.0, -0.4, true);
    pub const MONO: TextStyle = ts(Face::Mono, 12.0, 0.0, false);
    pub const WORDMARK: TextStyle = ts(Face::SemiBold, 15.0, 3.0, false);
    pub const NUMERIC: TextStyle = ts(Face::Medium, 12.0, 0.0, true);
    pub const NUMERIC_LARGE: TextStyle = ts(Face::SemiBold, 16.0, 0.0, true);
    pub const NUMERIC_CAPTION: TextStyle = ts(Face::Medium, 11.0, 0.0, true);

    /// The styles by their C++ names (the gallery's scenes name them).
    pub fn by_name(n: &str) -> Option<TextStyle> {
        Some(match n {
            "Overline" => OVERLINE,
            "Caption" => CAPTION,
            "Small" => SMALL,
            "SmallStrong" => SMALL_STRONG,
            "Body" => BODY,
            "BodyStrong" => BODY_STRONG,
            "Label" => LABEL,
            "Title" => TITLE,
            "Heading" => HEADING,
            "Hero" => HERO,
            "Metric" => METRIC,
            "Mono" => MONO,
            "Wordmark" => WORDMARK,
            "Numeric" => NUMERIC,
            "NumericLarge" => NUMERIC_LARGE,
            "NumericCaption" => NUMERIC_CAPTION,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// Decodes the next UTF-8 code point at `*i`; advances `*i` (C++ `nextCodepoint`).
pub fn next_codepoint(s: &[u8], i: &mut usize) -> u32 {
    let c = s[*i];
    let mut cp = u32::from(c);
    let mut extra = 0;
    if c >= 0xF0 {
        cp = u32::from(c & 0x07);
        extra = 3;
    } else if c >= 0xE0 {
        cp = u32::from(c & 0x0F);
        extra = 2;
    } else if c >= 0xC0 {
        cp = u32::from(c & 0x1F);
        extra = 1;
    }
    *i += 1;
    let mut k = 0;
    while k < extra && *i < s.len() {
        cp = (cp << 6) | u32::from(s[*i] & 0x3F);
        k += 1;
        *i += 1;
    }
    cp
}

#[derive(Clone, Copy, Debug, Default)]
struct Glyph {
    advance: f32,
    bx: i32,
    by: i32,
    w: i32,
    h: i32,
    u0: f32,
    v0: f32,
    u1: f32,
    v1: f32,
}

const ATLAS: i32 = 1024;

#[derive(Debug)]
struct Atlas {
    font: Handle,
    ascent: i32,
    descent: i32,
    tex: Option<TextureId>,
    pixels: Vec<u8>,
    pen_x: i32,
    pen_y: i32,
    row_h: i32,
    /// What the texture does not have yet: x0, y0, x1, y1.
    dirty: Option<[i32; 4]>,
    glyphs: FastMap<u32, Glyph>,
    kerning: FastMap<(u32, u32), i32>,
    digit_advance: f32,
    last_used: u64,
}

/// The glyph and kerning tables are read for every character measured or drawn (a long elided line,
/// a wrapped tooltip: thousands of lookups a frame). Their keys are small integers from this process,
/// not attacker-chosen, so the standard map's DoS-resistant SipHash buys nothing here: a multiplicative
/// hash (as the C++ `std::hash<unsigned>` tables are, in effect) keeps the measurement as cheap as
/// C++'s (P7C_PLAN.md V11). Only lookups: iteration order never matters.
#[derive(Debug, Default)]
struct FastHasher(u64);

impl std::hash::Hasher for FastHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write_u64(u64::from(b));
        }
    }
    fn write_u32(&mut self, v: u32) {
        self.write_u64(u64::from(v));
    }
    fn write_u64(&mut self, v: u64) {
        self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

type FastMap<K, V> = HashMap<K, V, std::hash::BuildHasherDefault<FastHasher>>;

fn is_digit(cp: u32) -> bool {
    (u32::from(b'0')..=u32::from(b'9')).contains(&cp)
}

impl Atlas {
    fn glyph(&mut self, dc: Handle, cp: u32) -> Glyph {
        if let Some(g) = self.glyphs.get(&cp) {
            return *g;
        }
        let mut g = Glyph::default();
        let old = sys::SelectObject(dc, self.font);
        let (gm, bits) = sys::glyph_gray8(dc, cp);
        g.advance = f32::from(gm.cell_inc_x);
        if let Some(buf) = bits {
            let (w, h) = (gm.black_box_x as i32, gm.black_box_y as i32);
            let pitch = (w + 3) & !3;
            if self.pen_x + w + 1 >= ATLAS {
                self.pen_x = 1;
                self.pen_y += self.row_h + 1;
                self.row_h = 0;
            }
            if self.pen_y + h + 1 < ATLAS {
                for y in 0..h {
                    for x in 0..w {
                        let cov = f32::from(buf[(y * pitch + x) as usize]) / 64.0;
                        // Slight gamma lift keeps light-on-dark text from looking thin.
                        let v = clampf(cov, 0.0, 1.0).powf(0.85);
                        self.pixels[((self.pen_y + y) * ATLAS + self.pen_x + x) as usize] = (v * 255.0 + 0.5) as u8;
                    }
                }
                g.w = w;
                g.h = h;
                g.bx = gm.origin_x;
                g.by = gm.origin_y;
                g.u0 = self.pen_x as f32 / ATLAS as f32;
                g.v0 = self.pen_y as f32 / ATLAS as f32;
                g.u1 = (self.pen_x + w) as f32 / ATLAS as f32;
                g.v1 = (self.pen_y + h) as f32 / ATLAS as f32;
                let (x, y) = (self.pen_x, self.pen_y);
                let d = self.dirty.unwrap_or([x, y, x, y]);
                self.dirty = Some([d[0].min(x), d[1].min(y), d[2].max(x + w), d[3].max(y + h)]);
                self.pen_x += w + 1;
                self.row_h = self.row_h.max(h);
            }
        }
        sys::SelectObject(dc, old);
        self.glyphs.insert(cp, g);
        g
    }

    fn digit_advance(&mut self, dc: Handle) -> f32 {
        if self.digit_advance <= 0.0 {
            for d in u32::from(b'0')..=u32::from(b'9') {
                self.digit_advance = maxf(self.digit_advance, self.glyph(dc, d).advance);
            }
        }
        self.digit_advance
    }

    fn advance(&mut self, dc: Handle, s: &TextStyle, cp: u32) -> f32 {
        if s.tabular && is_digit(cp) {
            return self.digit_advance(dc);
        }
        self.glyph(dc, cp).advance
    }

    fn kern(&self, s: &TextStyle, prev: u32, cp: u32) -> i32 {
        if prev == 0 || (s.tabular && (is_digit(prev) || is_digit(cp))) {
            return 0;
        }
        self.kerning.get(&(prev, cp)).copied().unwrap_or(0)
    }

    /// The texture, with every glyph rasterized so far.
    fn upload(&mut self, r: &mut Renderer) -> TextureId {
        let dirty = self.dirty.take();
        let Some(id) = self.tex else {
            let id = r.create_texture(ATLAS, ATLAS, Format::Alpha, self.pixels.clone());
            self.tex = Some(id);
            return id;
        };
        if let Some([x0, y0, x1, y1]) = dirty {
            let row = |y: i32| &self.pixels[(y * ATLAS + x0) as usize..(y * ATLAS + x1) as usize];
            r.update_texture(id, x0, y0, x1 - x0, y1 - y0, (y0..y1).flat_map(row).copied().collect());
        }
        id
    }
}

// The four faces. In `Vigil.dll` they come from the host (the DLL's own resources, the copies the C++
// toolkit registers: P7C_PLAN.md D11), so the library does not carry them a second time; the preview
// harness and the tests embed them (feature `embedded-fonts`, on by default).
#[cfg(feature = "embedded-fonts")]
static REGULAR: &[u8] = include_bytes!("../../../../assets/fonts/Inter-Regular.ttf");
#[cfg(feature = "embedded-fonts")]
static MEDIUM: &[u8] = include_bytes!("../../../../assets/fonts/Inter-Medium.ttf");
#[cfg(feature = "embedded-fonts")]
static SEMIBOLD: &[u8] = include_bytes!("../../../../assets/fonts/Inter-SemiBold.ttf");
#[cfg(feature = "embedded-fonts")]
static DISPLAY: &[u8] = include_bytes!("../../../../assets/fonts/InterDisplay-SemiBold.ttf");

static HOST_FONTS: std::sync::Mutex<Option<[&'static [u8]; 4]>> = std::sync::Mutex::new(None);

/// The four faces (Regular, Medium, SemiBold, Display SemiBold) from the host, registered instead of
/// the embedded ones by every `Fonts` that registers after this call.
pub fn set_font_data(faces: [&'static [u8]; 4]) {
    *HOST_FONTS.lock().unwrap_or_else(|e| e.into_inner()) = Some(faces);
}

fn font_data() -> Vec<&'static [u8]> {
    if let Some(f) = *HOST_FONTS.lock().unwrap_or_else(|e| e.into_inner()) {
        return f.to_vec();
    }
    #[cfg(feature = "embedded-fonts")]
    {
        vec![REGULAR, MEDIUM, SEMIBOLD, DISPLAY]
    }
    #[cfg(not(feature = "embedded-fonts"))]
    {
        Vec::new()
    }
}

/// The fonts (`Fonts`).
#[derive(Debug)]
pub struct Fonts {
    scale: f32,
    frame: u64,
    registered: bool,
    mem_fonts: Vec<Handle>,
    atlases: BTreeMap<(i32, i32), Atlas>,
    dc: Handle,
}

impl Default for Fonts {
    fn default() -> Fonts {
        Fonts::new()
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        for a in self.atlases.values() {
            if a.font != 0 {
                sys::DeleteObject(a.font);
            }
        }
        for &h in &self.mem_fonts {
            sys::RemoveFontMemResourceEx(h);
        }
        if self.dc != 0 {
            sys::DeleteDC(self.dc);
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

impl Fonts {
    pub fn new() -> Fonts {
        Fonts { scale: 1.0, frame: 1, registered: false, mem_fonts: Vec::new(), atlases: BTreeMap::new(), dc: 0 }
    }

    fn register_fonts(&mut self) {
        if self.registered {
            return;
        }
        self.registered = true;
        for data in font_data() {
            let h = sys::add_font_mem(data);
            if h != 0 {
                self.mem_fonts.push(h);
            }
        }
        self.dc = sys::CreateCompatibleDC(0);
    }

    /// Registers the embedded faces; safe to call repeatedly.
    pub fn initialize(&mut self) -> bool {
        self.register_fonts();
        !self.mem_fonts.is_empty()
    }

    fn create_font(&self, face: Face, px: i32) -> Handle {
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

    fn atlas(&mut self, s: &TextStyle) -> (i32, i32) {
        self.register_fonts();
        let px = 6.max((s.size * self.scale).round() as i32);
        let key = (s.face as i32, px);
        if let Some(a) = self.atlases.get_mut(&key) {
            a.last_used = self.frame;
            return key;
        }
        let font = self.create_font(s.face, px);
        let old = sys::SelectObject(self.dc, font);
        let tm = sys::text_metrics(self.dc);
        let mut kerning = FastMap::default();
        for p in sys::kerning_pairs(self.dc) {
            kerning.insert((u32::from(p.first), u32::from(p.second)), p.amount);
        }
        sys::SelectObject(self.dc, old);
        self.atlases.insert(
            key,
            Atlas {
                font,
                ascent: tm.tmAscent,
                descent: tm.tmDescent,
                tex: None,
                pixels: vec![0u8; (ATLAS * ATLAS) as usize],
                pen_x: 1,
                pen_y: 1,
                row_h: 0,
                dirty: None,
                glyphs: FastMap::default(),
                kerning,
                digit_advance: 0.0,
                last_used: self.frame,
            },
        );
        key
    }

    /// Tracking in whole device pixels.
    fn tracking_px(&self, s: &TextStyle) -> f32 {
        (s.tracking * self.scale).round()
    }

    /// Gives the textures back; the next text makes new ones.
    pub fn release_graphics(&mut self, r: &mut Renderer) {
        for a in self.atlases.values_mut() {
            if let Some(id) = a.tex.take() {
                r.delete_texture(id);
            }
        }
    }

    pub fn set_scale(&mut self, scale: f32) {
        if (scale - self.scale).abs() < 1e-3 {
            return;
        }
        self.scale = scale;
    }

    /// Frees atlases unused for ~10 s (once per frame).
    pub fn collect(&mut self, r: &mut Renderer) {
        self.frame += 1;
        let frame = self.frame;
        self.atlases.retain(|_, a| {
            if frame - a.last_used > 600 {
                if let Some(id) = a.tex {
                    r.delete_texture(id);
                }
                if a.font != 0 {
                    sys::DeleteObject(a.font);
                }
                false
            } else {
                true
            }
        });
    }

    pub fn line_height(&mut self, s: &TextStyle) -> f32 {
        let k = self.atlas(s);
        let a = &self.atlases[&k];
        (a.ascent + a.descent) as f32 / self.scale
    }

    pub fn ascent(&mut self, s: &TextStyle) -> f32 {
        let k = self.atlas(s);
        self.atlases[&k].ascent as f32 / self.scale
    }

    pub fn width(&mut self, s: &TextStyle, text: &str) -> f32 {
        let k = self.atlas(s);
        let tracking = self.tracking_px(s);
        let dc = self.dc;
        let a = self.atlases.get_mut(&k).expect("atlas");
        let bytes = text.as_bytes();
        let mut w = 0f32;
        let mut prev = 0u32;
        let mut i = 0usize;
        while i < bytes.len() {
            let cp = next_codepoint(bytes, &mut i);
            w += a.kern(s, prev, cp) as f32;
            w += a.advance(dc, s, cp) + tracking;
            prev = cp;
        }
        if !text.is_empty() {
            w -= tracking;
        }
        w / self.scale
    }

    pub fn ellipsize(&mut self, s: &TextStyle, text: &str, max_width: f32) -> String {
        if max_width <= 0.0 || self.width(s, text) <= max_width {
            return text.to_string();
        }
        let dots = "\u{2026}";
        let dw = self.width(s, dots);
        // C++ measures every prefix from scratch (quadratic). Each prefix's width is accumulated here
        // from the same terms in the same order as `width` sums them, so every comparison — and the
        // cut — is bit for bit the same, in linear time (P7C: long elided lines, the Status log).
        let k = self.atlas(s);
        let tracking = self.tracking_px(s);
        let scale = self.scale;
        let dc = self.dc;
        let a = self.atlases.get_mut(&k).expect("atlas");
        let bytes = text.as_bytes();
        let mut acc = 0f32;
        let mut prev = 0u32;
        let mut i = 0usize;
        let mut end = 0usize;
        while i < bytes.len() {
            let cp = next_codepoint(bytes, &mut i);
            acc += a.kern(s, prev, cp) as f32;
            acc += a.advance(dc, s, cp) + tracking;
            prev = cp;
            // `width` of the prefix: the sum, less the last tracking, in dp.
            if (acc - tracking) / scale + dw > max_width {
                break;
            }
            end = i;
        }
        String::from_utf8_lossy(&bytes[..end]).into_owned() + dots
    }

    /// Draws with the top of the line box at `y`. Returns the advance width (dp).
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        r: &mut Renderer,
        s: &TextStyle,
        x: f32,
        y: f32,
        text: &str,
        c: Color,
        align: Align,
        max_width: f32,
    ) -> f32 {
        if text.is_empty() || c.a <= 0.0 {
            return 0.0;
        }
        let clipped;
        let text = if max_width > 0.0 {
            clipped = self.ellipsize(s, text, max_width);
            clipped.as_str()
        } else {
            text
        };
        let w = self.width(s, text);
        let mut x = x;
        if align == Align::Center {
            x -= w * 0.5;
        } else if align == Align::Right {
            x -= w;
        }
        let k = self.atlas(s);
        let dc = self.dc;
        let sc = self.scale;
        let tracking = self.tracking_px(s);
        let a = self.atlases.get_mut(&k).expect("atlas");
        let bytes = text.as_bytes();
        // Rasterize every glyph first so the texture is current before drawing.
        let mut i = 0usize;
        while i < bytes.len() {
            let cp = next_codepoint(bytes, &mut i);
            a.glyph(dc, cp);
        }
        if s.tabular {
            a.digit_advance(dc);
        }
        let texture = a.upload(r);
        let mut pen = (x * sc).round();
        let baseline = (y * sc).round() + a.ascent as f32;
        r.begin_glyphs(texture, c);
        let mut prev = 0u32;
        let mut i = 0usize;
        while i < bytes.len() {
            let cp = next_codepoint(bytes, &mut i);
            let g = a.glyph(dc, cp);
            pen += a.kern(s, prev, cp) as f32;
            let adv = a.advance(dc, s, cp);
            if g.w > 0 {
                let cell = if s.tabular && is_digit(cp) { ((adv - g.advance) * 0.5).round() } else { 0.0 };
                let gx = pen.round() + cell + g.bx as f32;
                let gy = baseline - g.by as f32;
                r.glyph(gx, gy, gx + g.w as f32, gy + g.h as f32, g.u0, g.v0, g.u1, g.v1);
            }
            pen += adv + tracking;
            prev = cp;
        }
        r.end_glyphs();
        w
    }

    /// Word-wraps into lines no wider than `max_w`.
    pub fn wrap(&mut self, s: &TextStyle, text: &str, max_w: f32) -> Vec<String> {
        let mut lines: Vec<Vec<u8>> = Vec::new();
        let mut line: Vec<u8> = Vec::new();
        let mut word: Vec<u8> = Vec::new();
        let str_of = |v: &[u8]| String::from_utf8_lossy(v).into_owned();
        let flush_word = |fonts: &mut Fonts, line: &mut Vec<u8>, word: &mut Vec<u8>, lines: &mut Vec<Vec<u8>>| {
            if word.is_empty() {
                return;
            }
            let candidate = if line.is_empty() {
                word.clone()
            } else {
                let mut c = line.clone();
                c.push(b' ');
                c.extend_from_slice(word);
                c
            };
            if !line.is_empty() && fonts.width(s, &str_of(&candidate)) > max_w {
                lines.push(std::mem::take(line));
                *line = word.clone();
            } else {
                *line = candidate;
            }
            word.clear();
        };
        for &ch in text.as_bytes() {
            if ch == b' ' {
                flush_word(self, &mut line, &mut word, &mut lines);
            } else if ch == b'\n' {
                flush_word(self, &mut line, &mut word, &mut lines);
                lines.push(std::mem::take(&mut line));
            } else {
                word.push(ch);
            }
        }
        flush_word(self, &mut line, &mut word, &mut lines);
        if !line.is_empty() {
            lines.push(line);
        }
        lines.iter().map(|l| str_of(l)).collect()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_wrapped(
        &mut self,
        r: &mut Renderer,
        s: &TextStyle,
        x: f32,
        y: f32,
        w: f32,
        text: &str,
        c: Color,
        line_gap: f32,
        max_lines: i32,
    ) -> f32 {
        let lines = self.wrap(s, text, w);
        let lh = self.line_height(s) + line_gap;
        let mut yy = y;
        for (i, l) in lines.iter().enumerate() {
            if max_lines > 0 && i as i32 == max_lines - 1 && lines.len() > max_lines as usize {
                self.draw(r, s, x, yy, &format!("{l} \u{2026}"), c, Align::Left, w);
                yy += lh;
                break;
            }
            self.draw(r, s, x, yy, l, c, Align::Left, 0.0);
            yy += lh;
        }
        yy - y
    }
}
