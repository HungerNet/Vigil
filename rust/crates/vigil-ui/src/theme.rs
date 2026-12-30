//! A theme is a complete design specification (surfaces, elevation strategy, radii, backdrop, accent, severity and chart
//! palettes), not a color swap. The nine built-in themes, accent choices, the Custom theme, higher contrast, and crossfade
//! transitions (the active theme is global).

use crate::anim::ease;
use crate::cpp::clampf;
use crate::gfx::Color;
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub name: &'static str,
    pub description: &'static str,
    pub light: bool,
    pub backdrop_tint: Color,
    pub backdrop_blur: f32,
    pub window_top: Color,
    pub window_bottom: Color,
    pub rail: Color,
    pub surface: Color,
    pub surface_raised: Color,
    pub surface_hover: Color,
    pub inset: Color,
    pub border: Color,
    pub border_strong: Color,
    pub divider: Color,
    pub highlight: Color,
    pub text: Color,
    pub text_muted: Color,
    pub text_faint: Color,
    pub text_on_accent: Color,
    pub accent: Color,
    pub sev_clear: Color,
    pub sev_notice: Color,
    pub sev_alert: Color,
    pub sev_critical: Color,
    pub verdict: Color,
    pub chart: [Color; 6],
    pub radius_window: f32,
    pub radius_card: f32,
    pub radius_control: f32,
    pub shadow_strength: f32,
    pub glow: f32,
}

impl Default for Theme {
    /// What a theme has before it is filled in (a color is opaque black).
    fn default() -> Theme {
        let k = Color::black();
        Theme {
            name: "",
            description: "",
            light: false,
            backdrop_tint: k,
            backdrop_blur: 1.0,
            window_top: k,
            window_bottom: k,
            rail: k,
            surface: k,
            surface_raised: k,
            surface_hover: k,
            inset: k,
            border: k,
            border_strong: k,
            divider: k,
            highlight: k,
            text: k,
            text_muted: k,
            text_faint: k,
            text_on_accent: k,
            accent: k,
            sev_clear: k,
            sev_notice: k,
            sev_alert: k,
            sev_critical: k,
            verdict: k,
            chart: [k; 6],
            radius_window: 18.0,
            radius_card: 14.0,
            radius_control: 9.0,
            shadow_strength: 1.0,
            glow: 0.5,
        }
    }
}

fn h(rgb: u32) -> Color {
    Color::hex(rgb, 1.0)
}
fn ha(rgb: u32, a: f32) -> Color {
    Color::hex(rgb, a)
}
fn set_chart(t: &mut Theme, c: [u32; 6]) {
    for i in 0..6 {
        t.chart[i] = h(c[i]);
    }
}

impl Theme {
    pub fn accent_soft(&self) -> Color {
        self.accent.with_alpha(if self.light { 0.12 } else { 0.14 })
    }

    /// Continuous severity color for a confidence (0..100).
    pub fn severity(&self, c: f32) -> Color {
        let c = clampf(c, 0.0, 100.0);
        let elevated = self.sev_notice.mix(&self.sev_alert, 0.45);
        if c < 15.0 {
            return self.sev_clear;
        }
        if c < 40.0 {
            return self.sev_clear.mix(&self.sev_notice, (c - 15.0) / 25.0);
        }
        if c < 65.0 {
            return self.sev_notice.mix(&elevated, (c - 40.0) / 25.0);
        }
        if c < 85.0 {
            return elevated.mix(&self.sev_alert, (c - 65.0) / 20.0);
        }
        self.sev_alert.mix(&self.sev_critical, (c - 85.0) / 15.0)
    }

    fn colors_mut(&mut self) -> [&mut Color; 22] {
        [
            &mut self.backdrop_tint,
            &mut self.window_top,
            &mut self.window_bottom,
            &mut self.rail,
            &mut self.surface,
            &mut self.surface_raised,
            &mut self.surface_hover,
            &mut self.inset,
            &mut self.border,
            &mut self.border_strong,
            &mut self.divider,
            &mut self.highlight,
            &mut self.text,
            &mut self.text_muted,
            &mut self.text_faint,
            &mut self.text_on_accent,
            &mut self.accent,
            &mut self.sev_clear,
            &mut self.sev_notice,
            &mut self.sev_alert,
            &mut self.sev_critical,
            &mut self.verdict,
        ]
    }

    /// Every color in declaration order (the fixture and blending use this order).
    pub fn colors(&self) -> [Color; 22] {
        [
            self.backdrop_tint,
            self.window_top,
            self.window_bottom,
            self.rail,
            self.surface,
            self.surface_raised,
            self.surface_hover,
            self.inset,
            self.border,
            self.border_strong,
            self.divider,
            self.highlight,
            self.text,
            self.text_muted,
            self.text_faint,
            self.text_on_accent,
            self.accent,
            self.sev_clear,
            self.sev_notice,
            self.sev_alert,
            self.sev_critical,
            self.verdict,
        ]
    }

    /// The floats in blending order.
    pub fn floats(&self) -> [f32; 6] {
        [self.backdrop_blur, self.radius_window, self.radius_card, self.radius_control, self.shadow_strength, self.glow]
    }

    fn floats_mut(&mut self) -> [&mut f32; 6] {
        [
            &mut self.backdrop_blur,
            &mut self.radius_window,
            &mut self.radius_card,
            &mut self.radius_control,
            &mut self.shadow_strength,
            &mut self.glow,
        ]
    }
}

fn midnight() -> Theme {
    let mut t = Theme { name: "Midnight", description: "Graphite with an iris accent", ..Theme::default() };
    t.backdrop_tint = ha(0x05070B, 0.58);
    t.window_top = h(0x131722);
    t.window_bottom = h(0x0E1117);
    t.rail = ha(0x0B0E13, 0.72);
    t.surface = h(0x161A23);
    t.surface_raised = h(0x1C212C);
    t.surface_hover = h(0x1F2531);
    t.inset = h(0x0B0E14);
    t.border = ha(0xFFFFFF, 0.06);
    t.border_strong = ha(0xFFFFFF, 0.11);
    t.divider = ha(0xFFFFFF, 0.05);
    t.highlight = ha(0xFFFFFF, 0.05);
    t.text = h(0xE8ECF3);
    t.text_muted = h(0x9AA3B2);
    t.text_faint = h(0x5F6878);
    t.text_on_accent = h(0x0B0E14);
    t.accent = h(0x8FA8FF);
    t.sev_clear = h(0x5CC8B2);
    t.sev_notice = h(0xE8B35A);
    t.sev_alert = h(0xF0766A);
    t.sev_critical = h(0xE5484D);
    t.verdict = h(0xC98BFF);
    set_chart(&mut t, [0x8FA8FF, 0x5CC8B2, 0xE8B35A, 0xF0766A, 0xB48CFF, 0x5EB8FF]);
    t
}

fn vesper() -> Theme {
    let mut t = midnight();
    t.name = "Vesper";
    t.description = "Warm espresso and candle gold";
    t.backdrop_tint = ha(0x0C0804, 0.56);
    t.window_top = h(0x1A1612);
    t.window_bottom = h(0x120F0C);
    t.rail = ha(0x0F0C0A, 0.7);
    t.surface = h(0x1D1915);
    t.surface_raised = h(0x241F1A);
    t.surface_hover = h(0x2A241E);
    t.inset = h(0x0E0B09);
    t.border = ha(0xFFE8C8, 0.07);
    t.border_strong = ha(0xFFE8C8, 0.12);
    t.divider = ha(0xFFE8C8, 0.05);
    t.highlight = ha(0xFFE8C8, 0.05);
    t.text = h(0xF2EADF);
    t.text_muted = h(0xB4A694);
    t.text_faint = h(0x7A6E61);
    t.text_on_accent = h(0x1A1208);
    t.accent = h(0xE2B866);
    t.sev_clear = h(0x8CC7A1);
    set_chart(&mut t, [0xE2B866, 0x8CC7A1, 0xD98E5F, 0xE8746A, 0xC9A7E8, 0x86B6D9]);
    t.glow = 0.65;
    t
}

fn obsidian() -> Theme {
    let mut t = midnight();
    t.name = "Obsidian";
    t.description = "True black, no shadows";
    t.backdrop_tint = ha(0x000000, 0.74);
    t.backdrop_blur = 0.6;
    t.window_top = h(0x050505);
    t.window_bottom = h(0x000000);
    t.rail = ha(0x000000, 0.0);
    t.surface = h(0x0A0A0A);
    t.surface_raised = h(0x121212);
    t.surface_hover = h(0x161616);
    t.inset = h(0x050505);
    t.border = ha(0xFFFFFF, 0.11);
    t.border_strong = ha(0xFFFFFF, 0.2);
    t.divider = ha(0xFFFFFF, 0.09);
    t.highlight = ha(0xFFFFFF, 0.0);
    t.text = h(0xF5F5F5);
    t.text_muted = h(0xA3A3A3);
    t.text_faint = h(0x6B6B6B);
    t.text_on_accent = h(0x000000);
    t.accent = h(0x4ADE9F);
    t.verdict = h(0xC084FC);
    t.radius_window = 14.0;
    t.radius_card = 10.0;
    t.radius_control = 7.0;
    t.shadow_strength = 0.0;
    t.glow = 0.3;
    set_chart(&mut t, [0x4ADE9F, 0xF5F5F5, 0xFACC15, 0xFB7185, 0xA78BFA, 0x60A5FA]);
    t
}

fn glacier() -> Theme {
    let mut t = Theme { name: "Glacier", description: "Light: cool paper, deep iris", light: true, ..Theme::default() };
    t.backdrop_tint = ha(0xE9EDF3, 0.62);
    t.window_top = h(0xFAFBFC);
    t.window_bottom = h(0xF3F5F8);
    t.rail = ha(0xEDF0F5, 0.85);
    t.surface = h(0xFFFFFF);
    t.surface_raised = h(0xFFFFFF);
    t.surface_hover = h(0xF1F3F7);
    t.inset = h(0xE9EDF3);
    t.border = ha(0x101828, 0.08);
    t.border_strong = ha(0x101828, 0.14);
    t.divider = ha(0x101828, 0.06);
    t.highlight = ha(0xFFFFFF, 0.6);
    t.text = h(0x121722);
    t.text_muted = h(0x566073);
    t.text_faint = h(0x8A93A3);
    t.text_on_accent = h(0xFFFFFF);
    t.accent = h(0x4C5FD7);
    t.sev_clear = h(0x13917B);
    t.sev_notice = h(0xB7791F);
    t.sev_alert = h(0xD2513F);
    t.sev_critical = h(0xC9302C);
    t.verdict = h(0x8A3FD1);
    set_chart(&mut t, [0x4C5FD7, 0x13917B, 0xB7791F, 0xD2513F, 0x8B5CF6, 0x0EA5E9]);
    t.shadow_strength = 0.45;
    t.glow = 0.2;
    t
}

fn aurora() -> Theme {
    let mut t = midnight();
    t.name = "Aurora";
    t.description = "Blue-violet, a cyan signal";
    t.backdrop_tint = ha(0x08081A, 0.55);
    t.window_top = h(0x171B3A);
    t.window_bottom = h(0x0C0E20);
    t.rail = ha(0x0A0C1C, 0.6);
    t.surface = h(0x161A36);
    t.surface_raised = h(0x1D2244);
    t.surface_hover = h(0x232951);
    t.inset = h(0x0A0C1A);
    t.border = ha(0xA0B4FF, 0.10);
    t.border_strong = ha(0xA0B4FF, 0.18);
    t.divider = ha(0xA0B4FF, 0.07);
    t.highlight = ha(0xC8D4FF, 0.07);
    t.text = h(0xEEF0FF);
    t.text_muted = h(0xA5ABD6);
    t.text_faint = h(0x6B71A0);
    t.text_on_accent = h(0x051018);
    t.accent = h(0x5EE0F0);
    t.verdict = h(0xE48AFF);
    set_chart(&mut t, [0x5EE0F0, 0xB48CFF, 0xF5C26B, 0xFF7A90, 0x7CF29A, 0x8FA8FF]);
    t.glow = 0.9;
    t
}

fn verdant() -> Theme {
    let mut t = midnight();
    t.name = "Verdant";
    t.description = "Forest green and chartreuse";
    t.backdrop_tint = ha(0x050A07, 0.6);
    t.window_top = h(0x131B16);
    t.window_bottom = h(0x0C120F);
    t.rail = ha(0x09100C, 0.72);
    t.surface = h(0x16201A);
    t.surface_raised = h(0x1C2821);
    t.surface_hover = h(0x213026);
    t.inset = h(0x0A100D);
    t.border = ha(0xD6F5E0, 0.07);
    t.border_strong = ha(0xD6F5E0, 0.12);
    t.divider = ha(0xD6F5E0, 0.05);
    t.highlight = ha(0xD6F5E0, 0.05);
    t.text = h(0xE7F2EA);
    t.text_muted = h(0x9DB4A6);
    t.text_faint = h(0x5F7568);
    t.text_on_accent = h(0x0E1606);
    t.accent = h(0xC5E27A);
    t.sev_clear = h(0x6FD0A5);
    t.sev_notice = h(0xE6C15A);
    set_chart(&mut t, [0xC5E27A, 0x6FD0A5, 0xE6C15A, 0xF08A6E, 0xB9A3F0, 0x7FC4E8]);
    t.radius_window = 20.0;
    t.radius_card = 16.0;
    t.glow = 0.55;
    t
}

fn dusk() -> Theme {
    let mut t = midnight();
    t.name = "Dusk";
    t.description = "Plum with a peach horizon";
    t.backdrop_tint = ha(0x0B060C, 0.58);
    t.window_top = h(0x1F1722);
    t.window_bottom = h(0x150F17);
    t.rail = ha(0x120C13, 0.7);
    t.surface = h(0x221A25);
    t.surface_raised = h(0x2A202D);
    t.surface_hover = h(0x302533);
    t.inset = h(0x110C12);
    t.border = ha(0xFFD9EA, 0.07);
    t.border_strong = ha(0xFFD9EA, 0.12);
    t.divider = ha(0xFFD9EA, 0.05);
    t.highlight = ha(0xFFD9EA, 0.06);
    t.text = h(0xF4EAF0);
    t.text_muted = h(0xBBA6B5);
    t.text_faint = h(0x7F6B7A);
    t.text_on_accent = h(0x1E0E08);
    t.accent = h(0xFFA27F);
    t.sev_clear = h(0x8ED1B8);
    t.sev_notice = h(0xF2C46B);
    t.sev_alert = h(0xFF7C7C);
    t.sev_critical = h(0xF04A5E);
    set_chart(&mut t, [0xFFA27F, 0x8ED1B8, 0xF2C46B, 0xFF7C7C, 0xC9A0F2, 0x86B8F0]);
    t.glow = 0.7;
    t
}

fn paper() -> Theme {
    let mut t = Theme { name: "Paper", description: "Light: warm paper, vermilion", light: true, ..Theme::default() };
    t.backdrop_tint = ha(0xEFE9DE, 0.66);
    t.backdrop_blur = 0.9;
    t.window_top = h(0xFBF8F2);
    t.window_bottom = h(0xF5F0E7);
    t.rail = ha(0xEFE8DC, 0.9);
    t.surface = h(0xFFFDF8);
    t.surface_raised = h(0xFFFFFF);
    t.surface_hover = h(0xF3EDE2);
    t.inset = h(0xEDE6DA);
    t.border = ha(0x2B2118, 0.09);
    t.border_strong = ha(0x2B2118, 0.16);
    t.divider = ha(0x2B2118, 0.07);
    t.highlight = ha(0xFFFFFF, 0.7);
    t.text = h(0x1F1A14);
    t.text_muted = h(0x6B5F52);
    t.text_faint = h(0x9A8E80);
    t.text_on_accent = h(0xFFFFFF);
    t.accent = h(0xC4472E);
    t.sev_clear = h(0x2E8A5E);
    t.sev_notice = h(0xAF7A1C);
    t.sev_alert = h(0xC4472E);
    t.sev_critical = h(0xA2201F);
    t.verdict = h(0x7A3E9D);
    set_chart(&mut t, [0xC4472E, 0x2E8A5E, 0xAF7A1C, 0x3F5FA8, 0x8A4FA0, 0x2C8C9C]);
    t.radius_window = 14.0;
    t.radius_card = 10.0;
    t.radius_control = 7.0;
    t.shadow_strength = 0.35;
    t.glow = 0.0;
    t
}

fn signal() -> Theme {
    let mut t = midnight();
    t.name = "Signal";
    t.description = "High contrast, easy to read";
    t.backdrop_tint = ha(0x000000, 0.86);
    t.backdrop_blur = 0.4;
    t.window_top = h(0x000000);
    t.window_bottom = h(0x000000);
    t.rail = ha(0x000000, 0.0);
    t.surface = h(0x0B0B0B);
    t.surface_raised = h(0x161616);
    t.surface_hover = h(0x222222);
    t.inset = h(0x000000);
    t.border = ha(0xFFFFFF, 0.30);
    t.border_strong = ha(0xFFFFFF, 0.48);
    t.divider = ha(0xFFFFFF, 0.22);
    t.highlight = ha(0xFFFFFF, 0.0);
    t.text = h(0xFFFFFF);
    t.text_muted = h(0xD6D6D6);
    t.text_faint = h(0xA8A8A8);
    t.text_on_accent = h(0x000000);
    t.accent = h(0xFFD400);
    t.sev_clear = h(0x00E676);
    t.sev_notice = h(0xFFD400);
    t.sev_alert = h(0xFF8A00);
    t.sev_critical = h(0xFF2D55);
    t.verdict = h(0xE040FB);
    set_chart(&mut t, [0xFFD400, 0x00E676, 0x40C4FF, 0xFF8A00, 0xE040FB, 0xFFFFFF]);
    t.radius_window = 12.0;
    t.radius_card = 8.0;
    t.radius_control = 6.0;
    t.shadow_strength = 0.0;
    t.glow = 0.0;
    t
}

/// The built-in themes.
pub fn themes() -> [Theme; 9] {
    [midnight(), vesper(), obsidian(), glacier(), aurora(), verdant(), dusk(), paper(), signal()]
}

/// The accent choices (index 0 = theme default, its color unused).
pub fn accent_choices() -> [(&'static str, Color); 16] {
    [
        ("Theme", Color::black()),
        ("Iris", h(0x8FA8FF)),
        ("Gold", h(0xE2B866)),
        ("Mint", h(0x4ADE9F)),
        ("Coral", h(0xFF8A73)),
        ("Violet", h(0xB48CFF)),
        ("Sky", h(0x5EB8FF)),
        ("Teal", h(0x2FD6C8)),
        ("Lime", h(0xB5E04C)),
        ("Lemon", h(0xFFE066)),
        ("Orange", h(0xFFA247)),
        ("Red", h(0xFF5F6D)),
        ("Rose", h(0xFF85A8)),
        ("Pink", h(0xF58BE4)),
        ("Blue", h(0x5C86FF)),
        ("Silver", h(0xC3CBD9)),
    ]
}

/// Parameters of the Custom theme.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CustomTheme {
    pub base: i32,
    pub hue: f32,
    /// The accent's saturation and brightness, as multiples of what suits the base.
    pub saturation: f32,
    pub brightness: f32,
    pub tint: f32,
    /// How far the hue of the surfaces is from the accent's, in degrees.
    pub surface_hue: f32,
    /// From -1, much darker surfaces, to 1, lighter ones.
    pub surface_light: f32,
    pub contrast: f32,
    pub radius: f32,
    pub glow: f32,
    /// Multiples of the base's shadows, and of how dark the game behind Vigil gets.
    pub shadow: f32,
    pub dim: f32,
}

impl Default for CustomTheme {
    fn default() -> CustomTheme {
        CustomTheme {
            base: 0,
            hue: 228.0,
            saturation: 1.0,
            brightness: 1.0,
            tint: 0.3,
            surface_hue: 0.0,
            surface_light: 0.0,
            contrast: 1.0,
            radius: 1.0,
            glow: 0.5,
            shadow: 1.0,
            dim: 1.0,
        }
    }
}

impl CustomTheme {
    /// Every value but the base, with the name it has in a theme code and at the end of its setting's key.
    pub fn values(&self) -> [(&'static str, f32); 11] {
        [
            ("hue", self.hue),
            ("saturation", self.saturation),
            ("brightness", self.brightness),
            ("tint", self.tint),
            ("surfaceHue", self.surface_hue),
            ("surfaceLight", self.surface_light),
            ("contrast", self.contrast),
            ("radius", self.radius),
            ("glow", self.glow),
            ("shadow", self.shadow),
            ("dim", self.dim),
        ]
    }

    fn set(&mut self, name: &str, v: f32) {
        let place = match name {
            "hue" => &mut self.hue,
            "saturation" => &mut self.saturation,
            "brightness" => &mut self.brightness,
            "tint" => &mut self.tint,
            "surfaceHue" => &mut self.surface_hue,
            "surfaceLight" => &mut self.surface_light,
            "contrast" => &mut self.contrast,
            "radius" => &mut self.radius,
            "glow" => &mut self.glow,
            "shadow" => &mut self.shadow,
            "dim" => &mut self.dim,
            _ => return,
        };
        *place = v;
    }

    /// With each value that `of` has for its name.
    pub fn read(base: i32, of: impl Fn(&str) -> Option<f32>) -> CustomTheme {
        let mut c = CustomTheme { base, ..CustomTheme::default() };
        for (name, _) in c.values() {
            if let Some(v) = of(name) {
                c.set(name, v);
            }
        }
        c
    }

    /// The theme as a line that somebody can give to a friend: the base's name, and what is not as it is delivered.
    pub fn code(&self) -> String {
        let all = themes();
        let mut out = format!("{CODE} {}", all[self.base.clamp(0, all.len() as i32 - 1) as usize].name);
        for ((name, v), (_, usual)) in self.values().into_iter().zip(CustomTheme::default().values()) {
            if v != usual || name == "hue" {
                let v = (f64::from(v) * 1000.0).round() / 1000.0;
                out += &format!(" {name}={v}");
            }
        }
        out
    }

    /// What such a line says. A value that this version does not know is left out; None when it is no theme code.
    pub fn of_code(code: &str) -> Option<CustomTheme> {
        let mut words = code.split_ascii_whitespace();
        if !words.next()?.eq_ignore_ascii_case(CODE) {
            return None;
        }
        let base = words.next()?;
        let base = themes().iter().position(|t| t.name.eq_ignore_ascii_case(base))?;
        let given: Vec<(&str, f32)> = words
            .filter_map(|w| w.split_once('='))
            .filter_map(|(name, v)| Some((name, v.parse::<f32>().ok().filter(|v| v.is_finite())?)))
            .collect();
        Some(CustomTheme::read(base as i32, |name| given.iter().find(|(n, _)| *n == name).map(|(_, v)| *v)))
    }

    /// The saturation and brightness (`hsv`'s) that the multiples 1 stand for.
    pub fn usual_accent(light: bool) -> (f32, f32) {
        if light { (0.62, 0.72) } else { (0.48, 1.0) }
    }

    /// The hue, saturation and brightness of the accent.
    pub fn accent_hsv(&self, light: bool) -> [f32; 3] {
        let (s, v) = CustomTheme::usual_accent(light);
        [self.hue, clampf(s * self.saturation, 0.0, 1.0), clampf(v * self.brightness, 0.0, 1.0)]
    }

    /// Bit for bit.
    fn same(&self, o: &CustomTheme) -> bool {
        let bits = |c: &CustomTheme| c.values().map(|(_, v)| v.to_bits());
        self.base == o.base && bits(self) == bits(o)
    }
}

/// What a theme code begins with.
const CODE: &str = "vigil-theme";

/// How far apart two colours are for the eye, from 1 to 21 (WCAG 2): 3 for a sign or a control, 4.5 for text.
pub fn contrast_ratio(a: &Color, b: &Color) -> f32 {
    let light = |c: &Color| {
        let part = |v: f32| if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        0.2126 * part(c.r) + 0.7152 * part(c.g) + 0.0722 * part(c.b) + 0.05
    };
    let (a, b) = (light(a), light(b));
    a.max(b) / a.min(b)
}

/// A colour's hue in degrees, saturation and brightness: what `hsv` makes it of.
pub fn hsv_of(c: &Color) -> [f32; 3] {
    let most = c.r.max(c.g).max(c.b);
    let d = most - c.r.min(c.g).min(c.b);
    if d < 1e-4 {
        return [220.0, 0.0, most];
    }
    let h = if most == c.r {
        ((c.g - c.b) / d) % 6.0
    } else if most == c.g {
        (c.b - c.r) / d + 2.0
    } else {
        (c.r - c.g) / d + 4.0
    } * 60.0;
    [if h < 0.0 { h + 360.0 } else { h }, d / most, most]
}

/// Linear blend of two themes; `light` follows the nearer one.
pub fn blend_themes(a: &Theme, b: &Theme, t: f32) -> Theme {
    let t = clampf(t, 0.0, 1.0);
    let mut o = *b;
    o.light = if t < 0.5 { a.light } else { b.light };
    let (ac, bc) = (a.colors(), b.colors());
    for (i, c) in o.colors_mut().into_iter().enumerate() {
        *c = ac[i].mix(&bc[i], t);
    }
    for i in 0..6 {
        o.chart[i] = a.chart[i].mix(&b.chart[i], t);
    }
    let (af, bf) = (a.floats(), b.floats());
    for (i, f) in o.floats_mut().into_iter().enumerate() {
        *f = af[i] + (bf[i] - af[i]) * t;
    }
    o
}

pub fn hsv(h: f32, s: f32, v: f32) -> Color {
    let h = ((h % 360.0) + 360.0) % 360.0 / 60.0;
    let i = h as i32;
    let f = h - i as f32;
    let (p, q, u) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
    match i {
        0 => Color::new(v, u, p, 1.0),
        1 => Color::new(q, v, p, 1.0),
        2 => Color::new(p, v, u, 1.0),
        3 => Color::new(p, q, v, 1.0),
        4 => Color::new(u, p, v, 1.0),
        _ => Color::new(v, p, q, 1.0),
    }
}

pub fn derive_custom_theme(c: &CustomTheme) -> Theme {
    let all = themes();
    let mut t = all[c.base.clamp(0, all.len() as i32 - 1) as usize];
    t.name = "Custom";
    t.description = "Your own variation";
    let [hue, saturation, brightness] = c.accent_hsv(t.light);
    let hue_color = hsv(hue, saturation, brightness);
    t.accent = hue_color;
    t.chart[0] = hue_color;
    let (dark, white) = (hsv(c.hue, 0.6, 0.08), h(0xFFFFFF));
    let usual = if t.light { white } else { dark };
    // Another one only where it cannot be read.
    t.text_on_accent = if contrast_ratio(&usual, &hue_color) >= 2.0 {
        usual
    } else if t.light {
        dark
    } else {
        white
    };
    let k = clampf(c.tint, 0.0, 1.0) * if t.light { 0.05 } else { 0.09 };
    let surface_hue = c.hue + c.surface_hue;
    let tint_to = if t.light { hsv(surface_hue, 0.25, 1.0) } else { hsv(surface_hue, 0.6, 0.35) };
    let light = clampf(c.surface_light, -1.0, 1.0);
    for s in [
        &mut t.window_top,
        &mut t.window_bottom,
        &mut t.surface,
        &mut t.surface_raised,
        &mut t.surface_hover,
        &mut t.inset,
    ] {
        let a = s.a;
        *s = s.mix(&tint_to, k);
        if light > 0.0 {
            *s = s.lighter(light * 0.12);
        } else if light < 0.0 {
            *s = s.darker(-light * if t.light { 0.12 } else { 0.7 });
        }
        s.a = a;
    }
    let ct = clampf(c.contrast, 0.8, 1.4);
    t.border.a = clampf(t.border.a * ct, 0.0, 0.6);
    t.border_strong.a = clampf(t.border_strong.a * ct, 0.0, 0.7);
    t.divider.a = clampf(t.divider.a * ct, 0.0, 0.5);
    if ct > 1.0 {
        t.text_muted = t.text_muted.mix(&t.text, (ct - 1.0) * 0.8);
        t.text_faint = t.text_faint.mix(&t.text_muted, (ct - 1.0) * 0.8);
    } else {
        t.text_faint = t.text_faint.mix(&t.window_bottom, (1.0 - ct) * 0.6);
    }
    let rs = clampf(c.radius, 0.5, 1.5);
    t.radius_window *= rs;
    t.radius_card *= rs;
    t.radius_control *= rs;
    t.glow = clampf(c.glow, 0.0, 1.0);
    t.shadow_strength *= clampf(c.shadow, 0.0, 2.0);
    t.backdrop_tint.a = clampf(t.backdrop_tint.a * c.dim, 0.0, 0.95);
    t
}

/// Secondary and faint text toward the primary text color, borders heavier (Accessibility).
pub fn with_higher_contrast(mut t: Theme) -> Theme {
    t.text_muted = t.text_muted.mix(&t.text, 0.40);
    t.text_faint = t.text_faint.mix(&t.text, 0.45);
    t.border = t.border.mix(&t.text, 0.10);
    t.border_strong = t.border_strong.mix(&t.text, 0.16);
    t.divider = t.divider.mix(&t.text, 0.08);
    t
}

struct Globals {
    theme: i32,
    accent: i32,
    custom: CustomTheme,
    contrast: bool,
    active: Theme,
    from: Theme,
    target: Theme,
    pending_start: bool,
    transitioning: bool,
    change_at: f64,
    last_change_at: f64,
    duration: f32,
}

static GLOBALS: Mutex<Option<Globals>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut Globals) -> R) -> R {
    let mut g = GLOBALS.lock().unwrap_or_else(|e| e.into_inner());
    let g = g.get_or_insert_with(|| {
        let m = midnight();
        Globals {
            theme: -1,
            accent: -1,
            custom: CustomTheme::default(),
            contrast: false,
            active: m,
            from: m,
            target: m,
            pending_start: false,
            transitioning: false,
            change_at: 0.0,
            last_change_at: -10.0,
            duration: 0.42,
        }
    });
    f(g)
}

/// The active theme (what is on screen).
pub fn theme() -> Theme {
    with(|g| g.active)
}

/// `index == themes().len()` selects the Custom theme. A change starts a crossfade.
pub fn set_theme(index: i32, accent_choice: i32, custom: &CustomTheme, higher_contrast: bool) {
    let all = themes();
    let index = index.clamp(0, all.len() as i32);
    let accent_choice = accent_choice.clamp(0, accent_choices().len() as i32 - 1);
    let is_custom = index == all.len() as i32;
    with(|g| {
        if index == g.theme
            && accent_choice == g.accent
            && higher_contrast == g.contrast
            && (!is_custom || custom.same(&g.custom))
        {
            return;
        }
        let first = g.theme < 0;
        g.theme = index;
        g.accent = accent_choice;
        g.custom = *custom;
        g.contrast = higher_contrast;
        let mut next = if is_custom { derive_custom_theme(custom) } else { all[index as usize] };
        if accent_choice > 0 && !is_custom {
            let mut a = accent_choices()[accent_choice as usize].1;
            if next.light {
                a = a.darker(0.28);
            }
            next.accent = a;
            next.chart[0] = a;
        }
        if higher_contrast {
            next = with_higher_contrast(next);
        }
        if first {
            g.active = next;
            g.from = next;
            g.target = next;
            return;
        }
        g.from = g.active;
        g.target = next;
        g.pending_start = true;
        g.transitioning = true;
    });
}

/// Advances the transition (once per frame). `motion` 0 = instant.
pub fn tick_theme(now: f64, motion: f32) {
    with(|g| {
        if !g.transitioning {
            return;
        }
        if g.pending_start {
            g.pending_start = false;
            g.duration = if now - g.last_change_at < 0.25 { 0.12 } else { 0.42 };
            g.change_at = now;
            g.last_change_at = now;
        }
        let k = if motion <= 0.01 {
            1.0
        } else {
            ((now - g.change_at) / f64::from(g.duration * if motion < 0.99 { 0.6 } else { 1.0 })) as f32
        };
        if k >= 1.0 {
            g.active = g.target;
            g.transitioning = false;
            return;
        }
        g.active = blend_themes(&g.from, &g.target, ease::emphasized(crate::cpp::maxf(0.0, k)));
    });
}

pub fn theme_transitioning() -> bool {
    with(|g| g.transitioning)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_theme_can_be_given_to_a_friend() {
        let mine = CustomTheme {
            base: 4,
            hue: 151.0,
            saturation: 1.35,
            surface_hue: -40.0,
            dim: 0.5,
            ..CustomTheme::default()
        };
        let code = mine.code();
        assert_eq!(code, "vigil-theme Aurora hue=151 saturation=1.35 surfaceHue=-40 dim=0.5");
        assert_eq!(CustomTheme::of_code(&format!("  {code}\n")), Some(mine));
        assert_eq!(
            CustomTheme::of_code("VIGIL-THEME paper later=3 hue=x glow=inf"),
            Some(CustomTheme { base: 7, ..CustomTheme::default() })
        );
        for none in ["", "vigil-theme", "vigil-theme Nothing hue=3", "hue=3", "{}"] {
            assert_eq!(CustomTheme::of_code(none), None, "{none:?}");
        }
    }

    #[test]
    fn a_colour_and_its_hue_belong_together() {
        for rgb in [0x8FA8FF, 0xE2B866, 0x4ADE9F, 0xFF8A73, 0x102030, 0xFFFFFF, 0x808080] {
            let c = h(rgb);
            let [hue, s, v] = hsv_of(&c);
            let back = hsv(hue, s, v);
            assert!([back.r - c.r, back.g - c.g, back.b - c.b].iter().all(|d| d.abs() < 1e-3), "{rgb:06x}");
        }
    }

    #[test]
    fn the_text_on_an_accent_can_be_read() {
        for base in 0..9 {
            for hue in (0..360).step_by(15) {
                for (saturation, brightness) in [(1.0, 1.0), (0.0, 0.3), (2.0, 0.4), (2.0, 1.4), (0.0, 1.4)] {
                    let c = CustomTheme { base, hue: hue as f32, saturation, brightness, ..CustomTheme::default() };
                    let t = derive_custom_theme(&c);
                    assert!(contrast_ratio(&t.text_on_accent, &t.accent) >= 2.0, "{c:?}");
                }
            }
        }
        assert!((contrast_ratio(&h(0xFFFFFF), &h(0x000000)) - 21.0).abs() < 0.01);
    }
}
