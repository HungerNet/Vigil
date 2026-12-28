//! The in-game HUD — detection notifications, the activation card shown after
//! injection, short notices (utility hotkeys), the match briefing and the summary after it. Drawn only while the menu is
//! closed.

use std::collections::VecDeque;

use vigil_detection::engine::Engine;
use vigil_detection::evidence::Text;
use vigil_detection::session::{Alert, ConfidencePoint};
use vigil_detection::types::game_context_name;
use vigil_ui::anim::{Spring, ease, motion, motion_level};
use vigil_ui::cpp::{clampf, minf};
use vigil_ui::font::{Align, type_ as ty};
use vigil_ui::gfx::{Color, Rect};
use vigil_ui::icons::{Icon, draw_icon, draw_logo, logo_dot_center, logo_dot_radius};
use vigil_ui::widgets::{Ui, chip, chip_width, divider, hash_bytes, hash_id, keycap, keycap_width, mix_id};

use crate::common::{checks_running, in_beta, sparkline, trend_label};
use crate::host::{self, Host};
use crate::match_summary::MatchSummary;
use crate::settings::{ConfigCache, Settings};
use crate::state::{lh, s, tw, txt, txta};
use crate::suspicion::{Briefing, HaloStyle, PlayerMarks, Tier, marks_of, player_halo, suspicion_label, tier_of};

const ACTIVATION_LIFE: f32 = 7.5;
const NOTICE_LIFE: f32 = 2.4;
const BRIEFING_LIFE: f32 = 7.5;
const BRIEFING_ROWS: i32 = 4;
const SUMMARY_LIFE: f32 = 10.0;
const MAX_TOASTS: i32 = 3;
/// The two sizes of a notification (`ui.toastSize`): compact, two lines, and detailed.
const TOAST_SIZE: [(f32, f32); 2] = [(304.0, 54.0), (364.0, 112.0)];
const TOAST_MARGIN: f32 = 18.0;
const TOAST_GAP: f32 = 10.0;

#[derive(Clone, Debug, Default)]
struct Toast {
    player_key: Text,
    name: Text,
    check: i32,
    checks: Vec<i32>,
    confidence: f32,
    first_confidence: f32,
    summary: Text,
    count: i32,
    born: f64,
    updated: f64,
    leaving: f64,
    x: Spring,
    y: Spring,
}

#[derive(Clone, Debug, Default)]
struct Notice {
    title: String,
    body: String,
    born: f64,
}

/// What the HUD draws with (`Hud::Context`).
pub struct HudCtx<'a> {
    pub ui: &'a mut Ui,
    pub e: &'a Engine,
    pub host: &'a mut dyn Host,
    pub settings: &'a Settings,
    pub cache: &'a mut ConfigCache,
    pub now: f64,
    pub life_sec: f32,
    pub places: Places,
    pub detailed: bool,
    pub menu_key: String,
    pub show_toasts: bool,
}

#[derive(Debug)]
pub struct Hud {
    toasts: VecDeque<Toast>,
    notices: VecDeque<Notice>,
    briefing: Briefing,
    briefing_at: f64,
    summary: MatchSummary,
    summary_at: f64,
    activation_at: f64,
    last_life: f32,
}

impl Default for Hud {
    fn default() -> Self {
        Hud {
            toasts: VecDeque::new(),
            notices: VecDeque::new(),
            briefing: Briefing::default(),
            briefing_at: -100.0,
            summary: MatchSummary::default(),
            summary_at: -100.0,
            activation_at: -100.0,
            last_life: 6.0,
        }
    }
}

/// The width of the cards about a match, and the height that is kept for one: a card hangs from the upper or stands on the lower edge of it.
pub const CARD_W: f32 = 420.0;
pub const CARD_ROOM: f32 = 150.0;
const CARD_MARGIN: f32 = 26.0;

/// Where the user has the overlay: shares of the free room, from the left and from the top.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Places {
    /// `ui.toastPosition`: top right, top left, bottom right, bottom left, or `toast`.
    pub position: i32,
    pub toast: [f32; 2],
    pub card: [f32; 2],
}

impl Places {
    pub const CUSTOM: i32 = 4;
    const CORNERS: [[f32; 2]; 4] = [[1.0, 0.0], [0.0, 0.0], [1.0, 1.0], [0.0, 1.0]];

    pub fn of(s: &Settings) -> Places {
        let share = |key: &str, usual: f64| (s.number(key, usual) as f32).clamp(0.0, 1.0);
        Places {
            position: s.number("ui.toastPosition", 0.0) as i32,
            toast: [share("ui.toastX", 1.0), share("ui.toastY", 0.0)],
            card: [share("ui.cardX", 0.5), share("ui.cardY", 0.0)],
        }
    }

    pub fn toast_share(&self) -> [f32; 2] {
        usize::try_from(self.position).ok().and_then(|p| Places::CORNERS.get(p)).copied().unwrap_or(self.toast)
    }

    /// A place in a corner has that corner's name.
    pub fn named(mut self) -> Places {
        self.toast = self.toast_share();
        self.position = Places::CORNERS.iter().position(|c| *c == self.toast).map_or(Places::CUSTOM, |i| i as i32);
        self
    }

    /// Whether notifications come from the right side, and whether the next one stands above.
    pub fn right(&self) -> bool {
        self.toast_share()[0] > 0.5
    }
    pub fn bottom(&self) -> bool {
        self.toast_share()[1] > 0.5
    }

    pub fn toast_room(&self, ui: &Ui) -> Rect {
        Rect::new(0.0, 0.0, ui.r.width(), ui.r.height()).inset(TOAST_MARGIN)
    }

    pub fn card_room(&self, ui: &Ui) -> Rect {
        Rect::new(0.0, 0.0, ui.r.width(), ui.r.height()).inset2(TOAST_MARGIN, CARD_MARGIN)
    }

    /// Whether the cards stand in the lower half.
    pub fn cards_low(&self) -> bool {
        self.card[1] > 0.5
    }

    /// Where a card of this size stands, `beyond` so much of what is nearer to the edge.
    pub fn card_rect(&self, ui: &Ui, beyond: f32, w: f32, h: f32) -> Rect {
        let room = self.card_room(ui);
        let x = room.x + self.card[0] * (room.w - w);
        let top = room.y + self.card[1] * (room.h - CARD_ROOM);
        let y = if self.cards_low() { top + CARD_ROOM - beyond - h } else { top + beyond };
        // None leaves the screen, unless the screen has no room at all.
        Rect::new(x, y.min(room.b() - h).max(minf(room.y, 8.0)), w, h)
    }
}

/// Where the notification in `slot` stands on the screen.
pub fn toast_rect(ui: &Ui, places: &Places, detailed: bool, slot: i32) -> Rect {
    let (w, h) = TOAST_SIZE[usize::from(detailed)];
    let (room, share) = (places.toast_room(ui), places.toast_share());
    let stack = slot as f32 * (h + TOAST_GAP);
    Rect::new(
        room.x + share[0] * (room.w - w),
        room.y + share[1] * (room.h - h) + if places.bottom() { -stack } else { stack },
        w,
        h,
    )
}

/// What a notification says: a player's, or the sample of the first start.
pub struct AlertCard<'a> {
    pub key: &'a [u8],
    pub name: &'a str,
    /// The check that fired last, and how many others did.
    pub check: &'a str,
    pub others: usize,
    pub summary: &'a str,
    pub count: i32,
    pub confidence: f32,
    pub first_confidence: f32,
    pub marks: PlayerMarks,
    pub born: f64,
    pub updated: f64,
    /// The confidence so far and the engine's time now; the last minute is shown.
    pub history: Option<(&'a [ConfidencePoint], f64)>,
    pub menu_key: &'a str,
    pub detailed: bool,
    /// How much of the time on screen is left (1 to 0).
    pub left: f32,
}

impl std::fmt::Debug for AlertCard<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "AlertCard({})", self.name)
    }
}

/// Draws one notification.
pub fn draw_alert_card(ui: &mut Ui, h: &mut dyn Host, bx: Rect, alpha: f32, a: &AlertCard<'_>) {
    let t = ui.th();
    let sev = t.severity(a.confidence);
    let bump = motion::pulse(ui.time, a.updated) * if a.updated > a.born { 1.0 } else { 0.0 };
    let check = if a.others > 0 { format!("{} +{}", a.check, a.others) } else { a.check.to_string() };
    if !a.detailed {
        return draw_compact_card(ui, h, bx, alpha, a, &check, bump);
    }

    ui.r.push_alpha(alpha);
    ui.r.shadow(bx, 16.0, 30.0, Color::new(0.0, 0.0, 0.0, if t.light { 0.18 } else { 0.55 }), 12.0, 0.0);
    ui.r.round_rect_gradient(bx, 16.0, t.surface_raised.lighter(if t.light { 0.0 } else { 0.035 }), t.surface_raised);
    ui.r.round_rect_stroke(bx, 16.0, 1.0, t.border_strong.mix(&sev, 0.25 + 0.5 * bump));

    let hs = HaloStyle {
        confidence: a.confidence,
        marks: a.marks,
        pulse_at: a.updated,
        cutout: t.surface_raised,
        ..HaloStyle::default()
    };
    player_halo(
        ui,
        h,
        mix_id(hash_id("toast-halo"), hash_bytes(a.key)),
        a.key,
        a.name.as_bytes(),
        Rect::new(bx.x + 14.0, bx.y + 16.0, 50.0, 50.0),
        &hs,
    );

    let tx = bx.x + 76.0;
    txta(ui, ty::OVERLINE, tx, bx.y + 15.0, &format!("DETECTION \u{b7} {check}"), sev, Align::Left, bx.w - 140.0);
    if a.count > 1 {
        let cnt = format!("\u{d7}{}", a.count);
        let cw = chip_width(ui, &cnt);
        chip(ui, Rect::new(bx.r() - cw - 14.0, bx.y + 11.0, cw, 19.0), &cnt, sev, false);
    }
    let nw = txta(ui, ty::TITLE, tx, bx.y + 31.0, a.name, t.text, Align::Left, bx.w - 180.0);
    let mut lx = tx + nw + 8.0;
    if a.marks.confirmed && lx + 20.0 < bx.r() - 14.0 {
        draw_icon(&mut ui.r, Icon::ShieldCheck, lx, bx.y + 33.0, 16.0, t.verdict, 1.7);
        lx += 22.0;
    }
    trend_label(ui, lx, bx.y + 35.0, a.confidence - a.first_confidence, false);
    txta(ui, ty::SMALL, tx, bx.y + 56.0, a.summary, t.text_muted, Align::Left, bx.w - 90.0);

    if let Some((history, t1)) = a.history {
        let chart = Rect::new(bx.x + 16.0, bx.y + 78.0, 120.0, 18.0);
        sparkline(ui, chart, history, t1 - 60e3, t1, sev.alpha(0.9), true);
    }
    let hint = "Investigate";
    let hw = tw(ui, ty::CAPTION, hint);
    let kw = keycap_width(ui, a.menu_key);
    let hx = bx.r() - 16.0 - hw - kw - 8.0;
    keycap(ui, Rect::new(hx, bx.y + 80.0, kw, 20.0), a.menu_key);
    txt(ui, ty::CAPTION, hx + kw + 8.0, bx.y + 83.0, hint, t.text_muted);
    if a.left > 0.01 {
        ui.r.round_rect(Rect::new(bx.x + 18.0, bx.b() - 5.0, (bx.w - 36.0) * a.left, 2.0), 1.0, sev.alpha(0.45));
    }
    ui.r.pop_alpha();
}

/// Who, which check, and what they did: two lines.
fn draw_compact_card(ui: &mut Ui, h: &mut dyn Host, bx: Rect, alpha: f32, a: &AlertCard<'_>, check: &str, bump: f32) {
    let t = ui.th();
    let sev = t.severity(a.confidence);
    ui.r.push_alpha(alpha);
    ui.r.shadow(bx, 14.0, 22.0, Color::new(0.0, 0.0, 0.0, if t.light { 0.16 } else { 0.5 }), 8.0, 0.0);
    ui.r.round_rect_gradient(bx, 14.0, t.surface_raised.lighter(if t.light { 0.0 } else { 0.035 }), t.surface_raised);
    ui.r.round_rect_stroke(bx, 14.0, 1.0, t.border_strong.mix(&sev, 0.25 + 0.5 * bump));
    let hs = HaloStyle {
        confidence: a.confidence,
        marks: a.marks,
        pulse_at: a.updated,
        cutout: t.surface_raised,
        ..HaloStyle::default()
    };
    let id = mix_id(hash_id("toast-halo"), hash_bytes(a.key));
    player_halo(ui, h, id, a.key, a.name.as_bytes(), Rect::new(bx.x + 9.0, bx.y + 8.0, 38.0, 38.0), &hs);

    let (tx, right) = (bx.x + 57.0, bx.r() - 14.0);
    let mut cx = right;
    if a.count > 1 {
        cx -= txta(ui, ty::SMALL, right, bx.y + 9.0, &format!("\u{d7}{}", a.count), t.text_faint, Align::Right, 0.0)
            + 6.0;
    }
    cx -= txta(ui, ty::SMALL_STRONG, cx, bx.y + 9.0, check, sev, Align::Right, 0.0) + 10.0;
    let mark = if a.marks.confirmed { 20.0 } else { 0.0 };
    let nw = txta(ui, ty::BODY_STRONG, tx, bx.y + 8.0, a.name, t.text, Align::Left, cx - tx - mark);
    if a.marks.confirmed {
        draw_icon(&mut ui.r, Icon::ShieldCheck, tx + nw + 6.0, bx.y + 10.0, 14.0, t.verdict, 1.7);
    }
    txta(ui, ty::SMALL, tx, bx.y + 28.0, a.summary, t.text_muted, Align::Left, right - tx);
    if a.left > 0.01 {
        ui.r.round_rect(Rect::new(bx.x + 16.0, bx.b() - 4.0, (bx.w - 32.0) * a.left, 2.0), 1.0, sev.alpha(0.45));
    }
    ui.r.pop_alpha();
}

impl std::fmt::Debug for HudCtx<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("HudCtx")
    }
}

/// The time that is left, and the end of [`Hud::begin_match_card`].
fn end_match_card(ui: &mut Ui, bx: Rect, age: f64, life: f32) {
    let t = ui.th();
    let f = clampf(1.0 - age as f32 / life, 0.0, 1.0);
    if f > 0.01 {
        ui.r.round_rect(Rect::new(bx.x + 22.0, bx.b() - 6.0, (bx.w - 44.0) * f, 2.0), 1.0, t.accent.alpha(0.45));
    }
    ui.r.pop_alpha();
}

impl Hud {
    pub fn show_briefing(&mut self, b: &Briefing, now: f64) {
        if b.entries.is_empty() {
            return;
        }
        self.briefing = b.clone();
        self.briefing_at = now;
        // The next match is more important than the last one.
        self.summary_at = -100.0;
    }

    pub fn show_summary(&mut self, s: MatchSummary, now: f64) {
        self.summary = s;
        self.summary_at = now;
        self.briefing_at = -100.0;
    }

    pub fn on_alert(&mut self, a: &Alert, now: f64) {
        for t in &mut self.toasts {
            if t.player_key == a.player_key && t.leaving < 0.0 {
                if !t.checks.contains(&a.check) {
                    t.checks.push(a.check);
                }
                t.check = a.check;
                t.confidence = a.confidence;
                t.summary = a.summary.clone();
                t.count += 1;
                t.updated = now;
                return;
            }
        }
        self.toasts.push_front(Toast {
            player_key: a.player_key.clone(),
            name: a.name.clone(),
            check: a.check,
            checks: vec![a.check],
            confidence: a.confidence,
            first_confidence: a.confidence,
            summary: a.summary.clone(),
            count: 1,
            born: now,
            updated: now,
            leaving: -1.0,
            x: Spring::default(),
            y: Spring::default(),
        });
        while self.toasts.len() > 8 {
            self.toasts.pop_back();
        }
    }

    pub fn show_activation(&mut self, now: f64) {
        self.activation_at = now;
    }

    pub fn notify(&mut self, title: &str, body: &str, now: f64) {
        self.notices.push_back(Notice { title: title.to_string(), body: body.to_string(), born: now });
        while self.notices.len() > 3 {
            self.notices.pop_front();
        }
    }

    pub fn clear(&mut self) {
        self.toasts.clear();
        self.notices.clear();
        self.briefing_at = -100.0;
        self.summary_at = -100.0;
    }

    pub fn on_scene_changed(&mut self) {
        self.toasts.clear();
        self.briefing_at = -100.0;
        self.briefing = Briefing::default();
    }

    fn life_of(t: &Toast, base: f32) -> f32 {
        let mut life = base + 1.5 * (3.min(t.checks.len() as i32 - 1)) as f32;
        if t.confidence >= 90.0 {
            life += 2.0;
        }
        life
    }

    pub fn idle(&self, now: f64) -> bool {
        if now - self.activation_at < f64::from(ACTIVATION_LIFE) + 0.5 {
            return false;
        }
        if now - self.briefing_at < f64::from(BRIEFING_LIFE) + 0.5 {
            return false;
        }
        if now - self.summary_at < f64::from(SUMMARY_LIFE) + 0.5 {
            return false;
        }
        if !self.notices.is_empty() {
            return false;
        }
        self.toasts.is_empty()
    }

    /// Player of the newest notification still on screen.
    pub fn focus_candidate(&self, now: f64) -> Text {
        for t in &self.toasts {
            if t.leaving < 0.0 && now - t.updated < f64::from(Hud::life_of(t, self.last_life)) {
                return t.player_key.clone();
            }
        }
        Text::new()
    }

    pub fn draw(&mut self, c: &mut HudCtx<'_>) {
        self.last_life = c.life_sec;
        if c.show_toasts {
            self.draw_toasts(c);
        }
        self.draw_activation(c);
        self.draw_briefing(c);
        self.draw_summary(c);
        self.draw_notices(c);
    }

    fn draw_toasts(&mut self, c: &mut HudCtx<'_>) {
        let t = c.ui.th();
        let checks = c.e.checks();
        let (right, bottom) = (c.places.right(), c.places.bottom());

        for tt in &mut self.toasts {
            if tt.leaving < 0.0 && c.now - tt.updated > f64::from(Hud::life_of(tt, c.life_sec)) {
                tt.leaving = c.now;
            }
        }
        self.toasts.retain(|tt| !(tt.leaving >= 0.0 && c.now - tt.leaving > f64::from(motion::TOAST_OUT)));

        let mut slot = 0;
        let mut hidden = 0;
        for i in 0..self.toasts.len() {
            if slot >= MAX_TOASTS {
                if self.toasts[i].leaving < 0.0 {
                    hidden += 1;
                }
                continue;
            }
            let place = toast_rect(c.ui, &c.places, c.detailed, slot);
            let dt = c.ui.dt;
            let tt = &mut self.toasts[i];
            if !tt.y.initialized {
                tt.y.snap(place.y);
            }
            let yy = tt.y.step(place.y, dt, motion::REFLOW.stiffness, motion::REFLOW.damping);
            if !tt.x.initialized {
                tt.x.snap(1.0);
            }
            let mut slide = tt.x.step(0.0, dt, motion::TOAST.stiffness, motion::TOAST.damping);
            let mut alpha = ease::out_cubic(motion::progress(c.now, tt.born, 0.16));
            if tt.leaving >= 0.0 {
                let k = motion::progress(c.now, tt.leaving, motion::TOAST_OUT);
                alpha = 1.0 - k;
                slide = k * k * 0.35;
            }
            let tt = tt.clone();
            let travel_x = (place.w + TOAST_MARGIN + 12.0) * slide * if motion_level() > 0.99 { 1.0 } else { 0.0 };
            let bx = Rect::new(place.x + if right { travel_x } else { -travel_x }, yy, place.w, place.h);

            let check_name = if tt.check >= 0 && (tt.check as usize) < checks.len() {
                checks[tt.check as usize].base.name
            } else {
                "Detection"
            };
            let history = c.e.session().find(&tt.player_key).and_then(|ri| {
                let rec = c.e.session().player(ri);
                let check = usize::try_from(tt.check).ok().and_then(|n| rec.checks.get(n))?;
                Some((&check.history[..], c.e.last_time_ms()))
            });
            let card = AlertCard {
                key: &tt.player_key,
                name: &s(&tt.name),
                check: check_name,
                others: tt.checks.len().saturating_sub(1),
                summary: &s(&tt.summary),
                count: tt.count,
                confidence: tt.confidence,
                first_confidence: tt.first_confidence,
                marks: marks_of(c.e, c.host, &tt.player_key),
                born: tt.born,
                updated: tt.updated,
                history,
                menu_key: &c.menu_key,
                detailed: c.detailed,
                left: clampf(1.0 - (c.now - tt.updated) as f32 / Hud::life_of(&tt, c.life_sec), 0.0, 1.0),
            };
            draw_alert_card(c.ui, c.host, bx, alpha, &card);
            slot += 1;
        }
        // Below them: how many more there are, and with compact ones the key that opens the newest.
        let ui = &mut *c.ui;
        let next = toast_rect(ui, &c.places, c.detailed, slot);
        let (y, shown) = (if bottom { next.b() - 24.0 } else { next.y }, self.toasts.iter().any(|tt| tt.leaving < 0.0));
        let at = |w: f32| Rect::new(if right { next.r() - w } else { next.x }, y, w, 24.0);
        if !c.detailed {
            let id = hash_id("toast-key");
            ui.value(id, 0.0);
            let k = ui.anim(id, if shown { 1.0 } else { 0.0 }, motion::SELECT);
            let newest = self.toasts.iter().find(|tt| tt.leaving < 0.0).or(self.toasts.front());
            if let (Some(tt), true) = (newest, k > 0.01) {
                let more = if hidden > 0 { format!(" \u{b7} {hidden} more") } else { String::new() };
                let text = format!("opens {}{more}", s(&tt.name));
                let kw = keycap_width(ui, &c.menu_key);
                let pill = at(kw + tw(ui, ty::CAPTION, &text) + 21.0);
                ui.r.push_alpha(k);
                ui.r.round_rect(pill, 12.0, t.surface_raised);
                ui.r.round_rect_stroke(pill, 12.0, 1.0, t.border_strong);
                keycap(ui, Rect::new(pill.x + 4.0, pill.y + 2.0, kw, 20.0), &c.menu_key);
                let l = lh(ui, ty::CAPTION);
                txt(ui, ty::CAPTION, pill.x + kw + 11.0, pill.cy() - l * 0.5, &text, t.text_muted);
                ui.r.pop_alpha();
            }
        } else if hidden > 0 {
            let more = format!("+{hidden} more \u{b7} open Vigil");
            let pill = at(tw(ui, ty::CAPTION, &more) + 22.0);
            ui.r.round_rect(pill, 12.0, t.surface_raised);
            ui.r.round_rect_stroke(pill, 12.0, 1.0, t.border_strong);
            let l = lh(ui, ty::CAPTION);
            txta(ui, ty::CAPTION, pill.cx(), pill.cy() - l * 0.5, &more, t.text_muted, Align::Center, 0.0);
        }
    }

    fn draw_activation(&mut self, c: &mut HudCtx<'_>) {
        let age = c.now - self.activation_at;
        if age < 0.0 || age > f64::from(ACTIVATION_LIFE) + 0.4 {
            return;
        }
        let t = c.ui.th();
        let (w, h) = (452.0f32, 196.0f32);
        let inn = ease::emphasized(motion::progress(c.now, self.activation_at, 0.42));
        let out = if age > f64::from(ACTIVATION_LIFE) {
            ease::in_out_cubic(((age - f64::from(ACTIVATION_LIFE)) / 0.4) as f32)
        } else {
            0.0
        };
        let alpha = inn * (1.0 - out);
        let away = (1.0 - inn) * motion::travel(26.0) + out * motion::travel(18.0);
        let ui = &mut *c.ui;
        let bx = c.places.card_rect(ui, 0.0, w, h).offset(0.0, if c.places.cards_low() { away } else { -away });
        ui.r.push_alpha(alpha);
        ui.r.shadow(bx, 20.0, 42.0, Color::new(0.0, 0.0, 0.0, if t.light { 0.2 } else { 0.6 }), 14.0, 0.0);
        ui.r.round_rect_gradient(bx, 20.0, t.window_top, t.window_bottom);
        ui.r.round_rect_stroke(bx, 20.0, 1.0, t.border_strong);
        if t.glow > 0.0 {
            ui.r.push_clip(bx);
            ui.r.shadow(
                Rect::new(bx.x + 20.0, bx.y - 80.0, 160.0, 120.0),
                60.0,
                110.0,
                t.accent.with_alpha(0.10 * t.glow),
                0.0,
                0.0,
            );
            ui.r.pop_clip();
        }

        let (lx, ly) = (bx.x + 26.0, bx.y + 24.0);
        let body = ease::out_cubic(motion::progress(c.now, self.activation_at + 0.1, 0.3));
        let flame = ease::out_back(motion::progress(c.now, self.activation_at + 0.35, 0.35), 2.2);
        ui.r.push_alpha(body);
        draw_logo(&mut ui.r, lx, ly, 40.0, t.text, Color::new(0.0, 0.0, 0.0, 0.0));
        ui.r.pop_alpha();
        let d = logo_dot_center();
        if flame > 0.01 {
            if t.glow > 0.0 {
                ui.r.circle(lx + d.x * 40.0, ly + d.y * 40.0, 9.0 * flame, t.accent.with_alpha(0.18 * t.glow));
            }
            ui.r.circle(lx + d.x * 40.0, ly + d.y * 40.0, logo_dot_radius() * 40.0 * flame, t.accent);
        }
        let rs = host::runtime_status(c.host);
        let edition = if rs.hosted { rs.place.edition().to_uppercase() } else { "VIGIL".into() };
        txt(ui, ty::OVERLINE, bx.x + 82.0, bx.y + 24.0, &edition, t.accent);
        txt(ui, ty::HEADING, bx.x + 82.0, bx.y + 38.0, "Vigil is active", t.text);

        let live = c.cache.get(c.settings, c.e).clone();
        let (enabled, trial) = checks_running(c.e, &live);
        let detail = c.e.context_detail();
        let where_ = if c.e.active() {
            format!(
                "Monitoring \u{b7} {}",
                if detail.is_empty() { game_context_name(c.e.context()).to_string() } else { s(detail).into_owned() }
            )
        } else {
            "Monitoring \u{b7} standing by until a game starts".to_string()
        };
        let items = [
            if rs.hosted { rs.place.game_in_short() } else { "Attached to the game".to_string() },
            match in_beta(enabled, trial).as_str() {
                "" => format!("{enabled} checks running"),
                all if trial == enabled => format!("{enabled} checks {all}"),
                some => format!("{enabled} checks, {some}"),
            },
            where_,
            "Interface ready".to_string(),
        ];
        let ui = &mut *c.ui;
        for (i, item) in items.iter().enumerate() {
            let i = i as i32;
            let k = ease::out_cubic(motion::progress(c.now, self.activation_at + 0.45 + f64::from(i) * 0.13, 0.22));
            let rx = bx.x + 26.0 + (i % 2) as f32 * (w * 0.5 - 6.0);
            let ry = bx.y + 86.0 + (i / 2) as f32 * 26.0;
            ui.r.push_alpha(k);
            ui.r.circle(rx + 8.0, ry + 8.0, 8.0, t.sev_clear.with_alpha(0.16));
            draw_icon(&mut ui.r, Icon::Check, rx + 2.0, ry + 2.0, 12.0, t.sev_clear, 2.0);
            txta(
                ui,
                ty::SMALL,
                rx + 24.0,
                ry + 1.0,
                item,
                t.text_muted,
                Align::Left,
                w * 0.5 - if i % 2 == 0 { 40.0 } else { 66.0 },
            );
            ui.r.pop_alpha();
        }
        divider(ui, bx.x + 22.0, bx.r() - 22.0, bx.b() - 46.0);
        let kw = keycap_width(ui, &c.menu_key);
        let mut hx = bx.x + 26.0;
        txt(ui, ty::SMALL, hx, bx.b() - 31.0, "Press", t.text_muted);
        hx += tw(ui, ty::SMALL, "Press") + 8.0;
        keycap(ui, Rect::new(hx, bx.b() - 33.0, kw, 21.0), &c.menu_key);
        hx += kw + 8.0;
        txt(ui, ty::SMALL, hx, bx.b() - 31.0, "to open Vigil, or type /vigil in chat.", t.text_muted);
        let f = clampf(1.0 - age as f32 / ACTIVATION_LIFE, 0.0, 1.0);
        if f > 0.01 {
            ui.r.round_rect(Rect::new(bx.x + 22.0, bx.b() - 6.0, (bx.w - 44.0) * f, 2.0), 1.0, t.accent.alpha(0.45));
        }
        ui.r.pop_alpha();
    }

    fn draw_briefing(&mut self, c: &mut HudCtx<'_>) {
        let age = c.now - self.briefing_at;
        if age < 0.0 || age > f64::from(BRIEFING_LIFE) + 0.35 || self.briefing.entries.is_empty() {
            return;
        }
        let t = c.ui.th();
        let rows = BRIEFING_ROWS.min(self.briefing.entries.len() as i32);
        let more = self.briefing.entries.len() as i32 - rows;
        let h = 50.0 + rows as f32 * 38.0 + if more > 0 { 24.0 } else { 0.0 } + 10.0;
        let line =
            format!("{} players \u{b7} {} worth knowing about", self.briefing.players, self.briefing.entries.len());
        let bx = self.begin_match_card(c, self.briefing_at, BRIEFING_LIFE, h, "MATCH BRIEFING", &line);
        let w = bx.w;
        let mut y = bx.y + 52.0;
        for i in 0..rows {
            let e = self.briefing.entries[i as usize].clone();
            let k = ease::out_cubic(motion::progress(c.now, self.briefing_at + 0.18 + f64::from(i) * 0.07, 0.24));
            c.ui.r.push_alpha(k);
            let hs =
                HaloStyle { confidence: e.suspicion, marks: e.marks, cutout: t.window_bottom, ..HaloStyle::default() };
            player_halo(
                c.ui,
                c.host,
                mix_id(hash_id("brief-halo"), hash_bytes(&e.key)),
                &e.key,
                &e.name,
                Rect::new(bx.x + 16.0, y, 30.0, 30.0),
                &hs,
            );
            let ui = &mut *c.ui;
            txta(ui, ty::BODY_STRONG, bx.x + 56.0, y, &s(&e.name), t.text, Align::Left, w * 0.4);
            let rc = if e.marks.confirmed {
                t.verdict
            } else if e.marks.watched {
                t.accent
            } else {
                t.text_muted
            };
            txta(
                ui,
                ty::CAPTION,
                bx.x + 56.0,
                y + 17.0,
                &s(&e.reason),
                if t.light { rc.darker(0.1) } else { rc },
                Align::Left,
                w - 180.0,
            );
            if tier_of(e.suspicion) != Tier::Clear {
                suspicion_label(ui, bx.r() - 18.0, y + 8.0, e.suspicion, Align::Right, true);
            }
            ui.r.pop_alpha();
            y += 38.0;
        }
        let ui = &mut *c.ui;
        if more > 0 {
            txt(
                ui,
                ty::CAPTION,
                bx.x + 56.0,
                y + 2.0,
                &format!("+{more} more \u{b7} {} to open Vigil", c.menu_key),
                t.text_faint,
            );
        }
        end_match_card(ui, bx, age, BRIEFING_LIFE);
    }

    /// How much of the cards' place the card of the start takes.
    fn activation_room(&self, now: f64) -> f32 {
        if now - self.activation_at < f64::from(ACTIVATION_LIFE) { 210.0 } else { 0.0 }
    }

    /// The card about a match (in the middle of the top, unless the user has moved it), with its heading: the briefing's and the summary's.
    fn begin_match_card(&self, c: &mut HudCtx<'_>, at: f64, life: f32, h: f32, title: &str, line: &str) -> Rect {
        let (ui, w, age) = (&mut *c.ui, CARD_W, c.now - at);
        let t = ui.th();
        let inn = ease::emphasized(motion::progress(c.now, at, 0.36));
        let out = if age > f64::from(life) { ease::in_out_cubic(((age - f64::from(life)) / 0.35) as f32) } else { 0.0 };
        let away = (1.0 - inn) * motion::travel(16.0) + out * motion::travel(10.0);
        let place = c.places.card_rect(ui, self.activation_room(c.now), w, h);
        let bx = place.offset(0.0, if c.places.cards_low() { away } else { -away });
        ui.r.push_alpha(inn * (1.0 - out));
        ui.r.shadow(bx, 18.0, 36.0, Color::new(0.0, 0.0, 0.0, if t.light { 0.18 } else { 0.55 }), 12.0, 0.0);
        ui.r.round_rect_gradient(bx, 18.0, t.window_top, t.window_bottom);
        ui.r.round_rect_stroke(bx, 18.0, 1.0, t.border_strong);
        draw_logo(&mut ui.r, bx.x + 18.0, bx.y + 15.0, 20.0, t.text, t.accent);
        txt(ui, ty::OVERLINE, bx.x + 46.0, bx.y + 13.0, title, t.accent);
        txta(ui, ty::BODY_STRONG, bx.x + 46.0, bx.y + 27.0, line, t.text, Align::Left, w - 64.0);
        bx
    }

    /// How high the summary's card is; 0 when there is none on the screen.
    fn summary_height(&self, now: f64) -> f32 {
        let age = now - self.summary_at;
        if age < 0.0 || age > f64::from(SUMMARY_LIFE) + 0.35 {
            return 0.0;
        }
        let (rows, more) = self.summary_rows();
        62.0 + if rows == 0 { 28.0 } else { rows as f32 * 38.0 } + if more > 0 { 24.0 } else { 0.0 }
    }

    fn summary_rows(&self) -> (usize, usize) {
        let all = self.summary.flagged.len();
        let rows = all.min(BRIEFING_ROWS as usize);
        (rows, all - rows)
    }

    fn draw_summary(&mut self, c: &mut HudCtx<'_>) {
        let h = self.summary_height(c.now);
        if h <= 0.0 {
            return;
        }
        let t = c.ui.th();
        let (rows, more) = self.summary_rows();
        let bx = self.begin_match_card(c, self.summary_at, SUMMARY_LIFE, h, "MATCH SUMMARY", &self.summary.headline());
        let mut y = bx.y + 54.0;
        if rows == 0 {
            draw_icon(&mut c.ui.r, Icon::Check, bx.x + 23.0, y + 2.0, 15.0, t.sev_clear, 2.0);
            txt(c.ui, ty::SMALL, bx.x + 46.0, y + 1.0, &self.outcome_line(), t.text_muted);
        }
        for (i, f) in self.summary.flagged.iter().take(rows).enumerate() {
            let k = ease::out_cubic(motion::progress(c.now, self.summary_at + 0.18 + i as f64 * 0.07, 0.24));
            c.ui.r.push_alpha(k);
            let hs =
                HaloStyle { confidence: f.confidence, marks: f.marks, cutout: t.window_bottom, ..HaloStyle::default() };
            let id = mix_id(hash_id("summary-halo"), hash_bytes(&f.key));
            player_halo(c.ui, c.host, id, &f.key, &f.name, Rect::new(bx.x + 16.0, y, 30.0, 30.0), &hs);
            let ui = &mut *c.ui;
            txta(ui, ty::BODY_STRONG, bx.x + 56.0, y, &s(&f.name), t.text, Align::Left, bx.w * 0.45);
            let sure = format!("{} \u{b7} {:.0}%", f.check, f.confidence);
            txta(ui, ty::CAPTION, bx.x + 56.0, y + 17.0, &sure, t.text_muted, Align::Left, bx.w - 200.0);
            let (word, color) = if f.reported { ("Reported", t.sev_clear) } else { ("Not reported", t.text_faint) };
            let ww = txta(ui, ty::SMALL, bx.r() - 18.0, y + 8.0, word, color, Align::Right, 0.0);
            if f.reported {
                draw_icon(&mut ui.r, Icon::Check, bx.r() - 18.0 - ww - 19.0, y + 8.0, 13.0, color, 2.0);
            }
            ui.r.pop_alpha();
            y += 38.0;
        }
        if more > 0 {
            let words = format!("+{more} more \u{b7} {} to open Vigil", c.menu_key);
            txt(c.ui, ty::CAPTION, bx.x + 56.0, y + 2.0, &words, t.text_faint);
        }
        end_match_card(c.ui, bx, c.now - self.summary_at, SUMMARY_LIFE);
    }

    /// Beneath the heading when nobody was flagged.
    fn outcome_line(&self) -> String {
        match self.summary.reported {
            0 => "Nobody was flagged.".into(),
            n => format!("Nobody was flagged. You reported {n}."),
        }
    }

    fn draw_notices(&mut self, c: &mut HudCtx<'_>) {
        let t = c.ui.th();
        while self.notices.front().is_some_and(|n| c.now - n.born > f64::from(NOTICE_LIFE) + 0.3) {
            self.notices.pop_front();
        }
        let mut beyond = self.activation_room(c.now);
        if c.now - self.briefing_at < f64::from(BRIEFING_LIFE) && !self.briefing.entries.is_empty() {
            beyond += 60.0 + BRIEFING_ROWS.min(self.briefing.entries.len() as i32) as f32 * 38.0 + 34.0;
        }
        let summary = self.summary_height(c.now);
        if summary > 0.0 {
            beyond += summary + 14.0;
        }
        let ui = &mut *c.ui;
        for n in &self.notices {
            let age = c.now - n.born;
            let inn = ease::out_cubic(motion::progress(c.now, n.born, 0.18));
            let out = if age > f64::from(NOTICE_LIFE) { ((age - f64::from(NOTICE_LIFE)) / 0.3) as f32 } else { 0.0 };
            let alpha = clampf(inn * (1.0 - out), 0.0, 1.0);
            let title_w = tw(ui, ty::BODY_STRONG, &n.title);
            let bw = if n.body.is_empty() { 0.0 } else { tw(ui, ty::SMALL, &n.body) + 12.0 };
            let w = title_w + bw + 58.0;
            let away = (1.0 - inn) * motion::travel(8.0);
            let place = c.places.card_rect(ui, beyond, w, 38.0);
            let pill = place.offset(0.0, if c.places.cards_low() { away } else { -away });
            ui.r.push_alpha(alpha);
            ui.r.shadow(pill, 19.0, 20.0, Color::new(0.0, 0.0, 0.0, if t.light { 0.14 } else { 0.45 }), 6.0, 0.0);
            ui.r.round_rect(pill, 19.0, t.surface_raised);
            ui.r.round_rect_stroke(pill, 19.0, 1.0, t.border_strong);
            draw_logo(&mut ui.r, pill.x + 14.0, pill.y + 10.0, 18.0, t.text, t.accent);
            let l = lh(ui, ty::BODY_STRONG);
            txt(ui, ty::BODY_STRONG, pill.x + 40.0, pill.cy() - l * 0.5, &n.title, t.text);
            if !n.body.is_empty() {
                let l = lh(ui, ty::SMALL);
                txt(ui, ty::SMALL, pill.x + 52.0 + title_w, pill.cy() - l * 0.5, &n.body, t.text_muted);
            }
            ui.r.pop_alpha();
            beyond += 46.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_in_a_corner_has_its_name() {
        let at = |position, toast| Places { position, toast, card: [0.5, 0.0] };
        assert_eq!(at(3, [0.3, 0.3]).toast_share(), [0.0, 1.0], "a corner does not look at the custom place");
        assert_eq!(at(Places::CUSTOM, [1.0, 1.0]).named().position, 2);
        assert_eq!(at(Places::CUSTOM, [0.3, 1.0]).named().position, Places::CUSTOM);
        assert_eq!(at(-7, [0.3, 1.0]).toast_share(), [0.3, 1.0], "a number that means nothing");
    }

    #[test]
    fn the_overlay_stays_on_the_screen() {
        let mut ui = Ui::new();
        for (w, h) in [(1600.0, 900.0), (480.0, 270.0)] {
            ui.r.begin(w as i32, h as i32, 1.0, false);
            for x in [0.0, 0.3, 0.5, 1.0] {
                for y in [0.0, 0.49, 0.51, 1.0] {
                    let p = Places { position: Places::CUSTOM, toast: [x, y], card: [x, y] };
                    let t = toast_rect(&ui, &p, false, 0);
                    let c = p.card_rect(&ui, 0.0, CARD_W, CARD_ROOM);
                    for (what, r) in [("notification", t), ("card", c)] {
                        assert!(
                            r.x >= 0.0 && r.y >= 0.0 && r.r() <= w && r.b() <= h,
                            "{what} at {x}, {y}: {r:?} in {w}x{h}"
                        );
                    }
                    // The second notification stands beside the first, towards the middle.
                    let next = toast_rect(&ui, &p, false, 1);
                    assert_eq!(next.y > t.y, !p.bottom());
                }
            }
        }
    }
}
