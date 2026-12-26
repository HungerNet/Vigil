//! Pictures drawn in memory: the window's frames where the system has no OpenGL for them, and Vigil's icon.

use crate::view::{H, W};
use crate::window::Draw;
use vigil_ui::font::Fonts;
use vigil_ui::gfx::{Color, Rect, Renderer};
use vigil_ui::icons::draw_logo;
use vigil_ui::soft::Soft;
use vigil_ui::theme::{CustomTheme, set_theme, theme};

/// How round the window's corners are, in dp.
const ROUND: f32 = 9.0;

/// How the window ends at its edges.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    /// The corners are cut out here.
    Round,
    Square,
    /// The system does it.
    Systems,
}

/// What draws the window's frames.
#[derive(Debug)]
pub struct Paper {
    soft: Soft,
    renderer: Renderer,
    fonts: Fonts,
    pub size: (usize, usize),
    pub scale: f32,
    pub buttons: Vec<crate::view::ButtonHit>,
}

impl Paper {
    pub fn new(scale: f32) -> Paper {
        set_theme(0, 0, &CustomTheme::default(), false);
        let size = ((W as f32 * scale) as usize, (H as f32 * scale) as usize);
        let soft = Soft::new(size.0 as i32, size.1 as i32);
        let renderer = Renderer::with_backend(Box::new(soft.clone()));
        Paper { soft, renderer, fonts: Fonts::new(), size, scale, buttons: Vec::new() }
    }

    /// One frame: rows from the top, 4 bytes a pixel, red first, the colours multiplied with the last.
    pub fn draw(&mut self, frame: Draw<'_>, mouse: (f32, f32), edge: Edge) -> Vec<u8> {
        self.soft.canvas().clear([0, 0, 0, 255]);
        self.renderer.begin(self.size.0 as i32, self.size.1 as i32, self.scale, true);
        self.fonts.set_scale(self.scale);
        self.buttons = frame(&mut self.renderer, &mut self.fonts, mouse);
        if edge != Edge::Systems {
            let (border, round) =
                (Rect::new(0.0, 0.0, W as f32, H as f32), if edge == Edge::Round { ROUND } else { 0.0 });
            self.renderer.round_rect_stroke(border, round, 1.0, theme().border_strong);
        }
        self.renderer.end();
        let mut pixels = rows_from_the_top(&self.soft, self.size.0);
        for p in pixels.chunks_exact_mut(4) {
            p[3] = 255;
        }
        if edge == Edge::Round {
            cut_corners(&mut pixels, self.size, ROUND * self.scale);
        }
        pixels
    }
}

fn rows_from_the_top(soft: &Soft, width: usize) -> Vec<u8> {
    let from_the_bottom = soft.canvas().read();
    from_the_bottom.chunks_exact(width * 4).rev().flatten().copied().collect()
}

/// Makes what is outside of the round corners transparent, with a soft edge.
fn cut_corners(pixels: &mut [u8], (w, h): (usize, usize), radius: f32) {
    let n = radius.ceil() as usize;
    for y in 0..n.min(h) {
        for x in 0..n.min(w) {
            let (dx, dy) = (radius - x as f32 - 0.5, radius - y as f32 - 0.5);
            let covered = (radius - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
            for (px, py) in [(x, y), (w - 1 - x, y), (x, h - 1 - y), (w - 1 - x, h - 1 - y)] {
                for c in &mut pixels[(py * w + px) * 4..][..4] {
                    *c = (f32::from(*c) * covered + 0.5) as u8;
                }
            }
        }
    }
}

/// Vigil's icon, as in `assets/brand/vigil-app-icon.svg`: `size` pixels wide and high, rows from the top, red first, the colours not
/// multiplied with the last byte.
pub fn icon(size: usize) -> Vec<u8> {
    let whole = icon_on([0, 0, 0, 255], size);
    let light = icon_on([255, 255, 255, 255], size);
    // What differs between a black and a white ground lets the ground through.
    let mut out = whole.clone();
    for ((o, dark), light) in out.chunks_exact_mut(4).zip(whole.chunks_exact(4)).zip(light.chunks_exact(4)) {
        let through = (0..3).map(|i| i32::from(light[i]) - i32::from(dark[i])).max().unwrap_or(0).clamp(0, 255);
        let alpha = 255 - through;
        for i in 0..3 {
            o[i] = if alpha == 0 { 0 } else { (i32::from(dark[i]) * 255 / alpha).min(255) as u8 };
        }
        o[3] = alpha as u8;
    }
    out
}

/// The mark alone, black, for a menu bar that gives it a colour. The colours are multiplied with the last byte, so they are all 0.
pub fn mark(size: usize) -> Vec<u8> {
    let soft = Soft::new(size as i32, size as i32);
    soft.canvas().clear([255, 255, 255, 255]);
    let mut r = Renderer::with_backend(Box::new(soft.clone()));
    r.begin(size as i32, size as i32, 1.0, true);
    draw_logo(&mut r, 0.0, 0.0, size as f32, Color::black(), Color::black());
    r.end();
    rows_from_the_top(&soft, size).chunks_exact(4).flat_map(|p| [0, 0, 0, 255 - p[0]]).collect()
}

fn icon_on(ground: [u8; 4], size: usize) -> Vec<u8> {
    let soft = Soft::new(size as i32, size as i32);
    soft.canvas().clear(ground);
    let mut r = Renderer::with_backend(Box::new(soft.clone()));
    let scale = size as f32 / 256.0;
    r.begin(size as i32, size as i32, scale.max(0.25), true);
    // (The renderer knows no smaller scale than that.)
    let k = scale / scale.max(0.25);
    let all = Rect::new(8.0 * k, 8.0 * k, 240.0 * k, 240.0 * k);
    r.round_rect_gradient(all, 56.0 * k, Color::rgb(0x171C29), Color::rgb(0x0C0F15));
    draw_logo(&mut r, 53.0 * k, 58.0 * k, 150.0 * k, Color::rgb(0xE8ECF3), Color::rgb(0x8FA8FF));
    r.end();
    rows_from_the_top(&soft, size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_has_round_corners() {
        let mut paper = Paper::new(1.0);
        let mut frame = |r: &mut Renderer, _: &mut Fonts, _: (f32, f32)| {
            r.rect(Rect::new(0.0, 0.0, W as f32, H as f32), Color::rgb(0x204060));
            Vec::new()
        };
        for edge in [Edge::Round, Edge::Square, Edge::Systems] {
            let pixels = paper.draw(&mut frame, (0.0, 0.0), edge);
            assert_eq!(pixels.len(), (W * H * 4) as usize);
            let corners = [0, W - 1, (H - 1) * W, H * W - 1].map(|i| pixels[i as usize * 4 + 3]);
            assert_eq!(corners, [if edge == Edge::Round { 0 } else { 255 }; 4]);
            let middle = ((H / 2 * W + W / 2) * 4) as usize;
            assert_eq!(pixels[middle..middle + 4], [0x20, 0x40, 0x60, 255]);
        }
    }

    #[test]
    fn the_icon_lets_the_ground_through_at_its_corners() {
        for size in [22, 48, 256] {
            let icon = icon(size);
            let at = |x: usize, y: usize| <[u8; 4]>::try_from(&icon[(y * size + x) * 4..][..4]).unwrap();
            assert_eq!((at(0, 0)[3], at(size - 1, size - 1)[3]), (0, 0));
            assert_eq!(at(size / 2, size / 8)[3], 255);
            assert!(at(size * 65 / 100, size * 45 / 100)[0] > 150, "the mark is light: {size}");
            if let Some(folder) = std::env::var_os("VIGIL_ICON_TO") {
                let from_the_bottom: Vec<u8> = icon.chunks_exact(size * 4).rev().flatten().copied().collect();
                let png = vigil_ui::png::encode(size, size, &from_the_bottom);
                std::fs::write(std::path::Path::new(&folder).join(format!("icon-{size}.png")), png).unwrap();
            }
        }
    }
}
