//! What the pages share: titles and icons, health, "ago" labels, the page header, sorted players, sparklines, trends, the
//! player avatar and presence.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use vigil_detection::check::CheckCategory;
use vigil_detection::engine::Engine;
use vigil_detection::matchtracker::{GamePhase, game_phase_name};
use vigil_detection::rules::Standing;
use vigil_detection::session::{ConfidencePoint, PlayerRecord};
use vigil_formats::config::EngineConfig;
use vigil_ui::cpp::{clampf, maxd, maxf};
use vigil_ui::font::{Align, type_ as ty};
use vigil_ui::gfx::{Color, Point, Rect, pt};
use vigil_ui::icons::{Icon, draw_icon};
use vigil_ui::theme::Theme;
use vigil_ui::widgets::{Ui, format_number, hash_bytes_seed, key_name, mix_id};

use crate::host;
use crate::settings::Settings;
use crate::state::{Ctx, Page, txt, txta};
use crate::suspicion::{HaloStyle, marks_of, player_halo};

pub fn page_title(p: Page) -> &'static str {
    match p {
        Page::Overview => "Overview",
        Page::Players => "Players",
        Page::Records => "Records",
        Page::Matches => "Matches",
        Page::Replays => "Replays",
        Page::Checks => "Checks",
        Page::Utilities => "Utilities",
        Page::Settings => "Settings",
        Page::Status => "Status",
        Page::Help => "Help",
    }
}

pub fn page_section(p: Page) -> &'static str {
    match p {
        Page::Overview => "Monitor",
        Page::Players | Page::Records | Page::Matches | Page::Replays => "Investigate",
        Page::Checks | Page::Utilities | Page::Settings => "Configure",
        Page::Status => "System",
        Page::Help => "System",
    }
}

pub fn page_purpose(p: Page) -> &'static str {
    match p {
        Page::Overview => "This game, right now.",
        Page::Players => "Everyone Vigil has seen.",
        Page::Records => "Players you marked, and saved profiles.",
        Page::Matches => "Past matches, and who was flagged.",
        Page::Replays => "Watch evidence and full matches again.",
        Page::Checks => "What Vigil looks for, and how strictly.",
        Page::Utilities => "Small helpers. Turn on what you like.",
        Page::Settings => "Changes are saved right away.",
        Page::Status => "Whether everything works.",
        Page::Help => "Something wrong, or a cheater that Vigil missed? Send it to us.",
    }
}

pub fn page_icon(p: Page) -> Icon {
    match p {
        Page::Overview => Icon::Overview,
        Page::Players => Icon::Players,
        Page::Records => Icon::Records,
        Page::Matches => Icon::History,
        Page::Replays => Icon::Play,
        Page::Checks => Icon::Checks,
        Page::Utilities => Icon::Utilities,
        Page::Settings => Icon::Settings,
        Page::Status => Icon::Status,
        Page::Help => Icon::Info,
    }
}

/// How many checks run (one that has nothing to judge here does not), and how many of those only collect evidence because they are in beta in this version and the user has not switched those on.
pub fn checks_running(e: &Engine, c: &EngineConfig) -> (usize, usize) {
    let on = (0..e.checks().len()).filter(|&i| e.checks()[i].base.runs(c));
    on.fold((0, 0), |(on, trial), i| (on + 1, trial + usize::from(e.only_collects(i))))
}

/// The checks in beta here, and whether that is every one that runs.
pub fn beta_checks(e: &Engine) -> (Vec<&'static str>, bool) {
    let names = |trial: bool| {
        let such = e.checks().iter().filter(move |c| match c.base.standing {
            Standing::Trial(_) => trial,
            Standing::On => !trial,
            Standing::Off(_) => false,
        });
        such.map(|c| c.base.name)
    };
    (names(true).collect(), names(false).next().is_none())
}

/// What a line that says how many checks run adds for those that only collect evidence.
pub fn in_beta(on: usize, trial: usize) -> String {
    match trial {
        0 => String::new(),
        n if n == on => "in beta".to_string(),
        n => format!("{n} in beta"),
    }
}

/// Whether the user has switched the beta checks on; `None` in a version whose checks are all confirmed.
pub fn beta(e: &Engine, s: &Settings) -> Option<bool> {
    let any = e.checks().iter().any(|c| matches!(c.base.standing, Standing::Trial(_)));
    s.index_of("alerts.trial").filter(|_| any).map(|i| s.get(i).b())
}

pub fn set_beta(ctx: &mut Ctx<'_>, on: bool) {
    if let Some(i) = ctx.settings.index_of("alerts.trial") {
        ctx.settings.set(ctx.host, i, if on { 1.0 } else { 0.0 });
    }
}

pub fn check_icon(id: &str) -> Icon {
    match id {
        "killaura" => Icon::KillAura,
        "reach" => Icon::Reach,
        "autoclicker" => Icon::AutoClicker,
        "velocity" => Icon::Velocity,
        "autoblock" => Icon::AutoBlock,
        "autototem" => Icon::Shield,
        "fly" => Icon::TrendUp,
        "automace" => Icon::Bolt,
        "shieldbreaker" => Icon::Shield,
        "lungeswap" => Icon::Speed,
        "autopearlcatch" => Icon::TrendUp,
        "triggerbot" => Icon::Target,
        "hitboxes" => Icon::Reach,
        "hitflick" => Icon::Velocity,
        "breachswap" => Icon::Bolt,
        "autoanchor" => Icon::Spark,
        "nuker" => Icon::Layers,
        "throwpot" => Icon::Bolt,
        "fakelag" => Icon::Pulse,
        "criticals" => Icon::Spark,
        "crystalaura" => Icon::Target,
        "speed" => Icon::Speed,
        "bhop" => Icon::BHop,
        "noslow" => Icon::NoSlow,
        "keepy" => Icon::KeepY,
        "safewalk" => Icon::FlatScaffold,
        "flatscaff" => Icon::FlatScaffold,
        "legitscaff" => Icon::LegitScaff,
        _ => Icon::Checks,
    }
}

pub fn category_icon(c: CheckCategory) -> Icon {
    match c {
        CheckCategory::Combat => Icon::Combat,
        CheckCategory::Movement => Icon::Movement,
        _ => Icon::World,
    }
}

/// `static_cast<int>(double)` for the label numbers.
fn trunc(v: f64) -> i64 {
    v as i64
}

pub fn ago_label(now_ms: f64, then_ms: f64) -> String {
    let s = maxd(0.0, (now_ms - then_ms) / 1000.0);
    if s < 5.0 {
        return "now".to_string();
    }
    if s < 60.0 {
        return format!("{}s ago", trunc(s) as i32);
    }
    if s < 3600.0 {
        return format!("{}m ago", trunc(s / 60.0) as i32);
    }
    let hours = trunc(s / 3600.0) as i32;
    if hours < 48 { format!("{hours}h ago") } else { format!("{}d ago", hours / 24) }
}

/// The wall clock the labels read: the tests set one; 0 (the default, and always in the game) reads the system clock.
static EPOCH_OVERRIDE: AtomicU64 = AtomicU64::new(0);

pub fn set_epoch_override(epoch_ms: f64) {
    EPOCH_OVERRIDE.store(epoch_ms.to_bits(), Ordering::Relaxed);
}

pub fn epoch_now_ms() -> f64 {
    let v = f64::from_bits(EPOCH_OVERRIDE.load(Ordering::Relaxed));
    if v != 0.0 { v } else { vigil_detection::clock::system_epoch_ms() }
}

/// The tick cost the pages show (average, peak): the engine's measured cost, or 0 while the preview harness makes or checks the
/// page references, because measured time differs from run to run. Never set in the game.
static FIXED_TICK_COST: AtomicBool = AtomicBool::new(false);

pub fn set_fixed_tick_cost(fixed: bool) {
    FIXED_TICK_COST.store(fixed, Ordering::Relaxed);
}

pub fn tick_cost_micros(avg: f64, peak: f64) -> (f64, f64) {
    if FIXED_TICK_COST.load(Ordering::Relaxed) { (0.0, 0.0) } else { (avg, peak) }
}

pub fn epoch_ago_label(epoch_ms: f64) -> String {
    ago_label(epoch_now_ms(), epoch_ms)
}

/// Draws the page title with its purpose on the same line; returns the y where content starts.
pub fn page_header(ui: &mut Ui, area: Rect, title: &str, subtitle: &str) -> f32 {
    let t = ui.th();
    let tw = txt(ui, ty::HEADING, area.x, area.y, title, t.text);
    if !subtitle.is_empty() {
        let y = area.y + ui.fonts.ascent(&ty::HEADING) - ui.fonts.ascent(&ty::BODY);
        txta(ui, ty::BODY, area.x + tw + 16.0, y, subtitle, t.text_muted, Align::Left, area.w - tw - 30.0);
    }
    area.y + 46.0
}

/// Players sorted for lists: the user's marks, then suspicion, then who is here right now.
pub fn sorted_players<'e>(e: &'e Engine, sort_mode: i32, filter: &str, include_local: bool) -> Vec<&'e PlayerRecord> {
    let f = vigil_detection::cpp::lower(filter.as_bytes());
    let mut out: Vec<&PlayerRecord> = Vec::new();
    for r in e.session().players() {
        if r.local && !include_local {
            continue;
        }
        if !f.is_empty() {
            let n = vigil_detection::cpp::lower(&r.name);
            if !contains(&n, &f) {
                continue;
            }
        }
        out.push(r);
    }
    let rank = |r: &PlayerRecord| {
        let mut s = maxf(r.suspicion, r.peak_suspicion * 0.35) + if r.evidence.is_empty() { 0.0 } else { 0.5 };
        if e.marks().confirmed(&r.key) {
            s += 1000.0;
        } else if e.marks().watched(&r.key) {
            s += 500.0;
        }
        s
    };
    let less = |a: &PlayerRecord, b: &PlayerRecord| -> bool {
        if sort_mode == 1 {
            return a.last_seen_ms > b.last_seen_ms;
        }
        if sort_mode == 2 {
            return a.name < b.name;
        }
        let (sa, sb) = (rank(a), rank(b));
        if (sa - sb).abs() > 0.01 {
            return sa > sb;
        }
        if a.present != b.present {
            return a.present;
        }
        a.name < b.name
    };
    stable_sort_by_less(&mut out, |a, b| less(a, b));
    out
}

/// Sorts stably by a "less" predicate (the result is unique for a strict weak order; the predicates here can be inconsistent
/// only for NaN, which records never hold).
pub fn stable_sort_by_less<T>(v: &mut [T], less: impl Fn(&T, &T) -> bool) {
    v.sort_by(|a, b| {
        if less(a, b) {
            std::cmp::Ordering::Less
        } else if less(b, a) {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    });
}

pub fn contains(hay: &[u8], needle: &[u8]) -> bool {
    needle.is_empty() || hay.windows(needle.len()).any(|w| w == needle)
}

/// `std::string::find` (byte offset of the first occurrence).
pub fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    hay.windows(needle.len()).position(|w| w == needle)
}

/// The points of a chart's line (from left to right) that can be seen: of those in the same column of pixels the first, the
/// lowest, the highest and the last.
pub fn visible_points(pts: &[Point], scale: f32) -> Vec<Point> {
    let column = |p: &Point| (p.x * scale).floor();
    let mut out = Vec::with_capacity(pts.len().min(1024));
    for group in pts.chunk_by(|a, b| column(a) == column(b)) {
        let by_y = |a: &usize, b: &usize| group[*a].y.total_cmp(&group[*b].y);
        let low = (0..group.len()).min_by(by_y).unwrap_or(0);
        let high = (0..group.len()).max_by(by_y).unwrap_or(0);
        let mut keep = [0, low.min(high), low.max(high), group.len() - 1].to_vec();
        keep.dedup();
        out.extend(keep.iter().map(|&i| group[i]));
    }
    out
}

pub fn sparkline(ui: &mut Ui, rc: Rect, pts: &[ConfidencePoint], t0: f64, t1: f64, c: Color, fill: bool) {
    if pts.is_empty() || t1 <= t0 {
        return;
    }
    let mut line: Vec<Point> = Vec::new();
    let mut last_v = 0f32;
    let mut started = false;
    for p in pts {
        if p.time_ms < t0 {
            last_v = p.value;
            started = true;
            continue;
        }
        if p.time_ms > t1 {
            break;
        }
        if line.is_empty() && started {
            line.push(pt(rc.x, rc.b() - rc.h * last_v / 100.0));
        }
        let x = rc.x + ((p.time_ms - t0) / (t1 - t0)) as f32 * rc.w;
        line.push(pt(x, rc.b() - rc.h * clampf(p.value, 0.0, 100.0) / 100.0));
        last_v = p.value;
    }
    if line.is_empty() {
        if !started {
            return;
        }
        line.push(pt(rc.x, rc.b() - rc.h * last_v / 100.0));
    }
    let lasty = line.last().expect("point").y;
    line.push(pt(rc.r(), lasty));
    let line = visible_points(&line, ui.r.scale());
    if fill {
        ui.r.area_under(&line, rc.b(), c.with_alpha(0.22 * c.a), c.with_alpha(0.0));
    }
    ui.r.polyline(&line, 1.6, c, false);
}

/// Confidence change over the last `window_ms`.
pub fn confidence_trend(history: &[ConfidencePoint], current: f32, now_ms: f64, window_ms: f64) -> f32 {
    if history.is_empty() {
        return 0.0;
    }
    let t0 = now_ms - window_ms;
    let mut before = if history[0].time_ms <= t0 { history[0].value } else { 0.0 };
    for p in history {
        if p.time_ms > t0 {
            break;
        }
        before = p.value;
    }
    current - before
}

/// Small "+12" / "−8" trend label; returns its width. Nothing for |delta| < 1.
pub fn trend_label(ui: &mut Ui, x: f32, y: f32, delta: f32, align_right: bool) -> f32 {
    if delta.abs() < 1.0 {
        return 0.0;
    }
    let t = ui.th();
    let up = delta > 0.0;
    let c = if up { t.sev_alert } else { t.sev_clear };
    let text = format!("{}{}", if up { "+" } else { "\u{2212}" }, format_number(f64::from(delta.abs()), 0));
    let w = ui.fonts.width(&ty::CAPTION, &text) + 18.0;
    let x0 = if align_right { x - w } else { x };
    draw_icon(&mut ui.r, if up { Icon::TrendUp } else { Icon::TrendDown }, x0, y + 0.5, 13.0, c, 1.6);
    txt(ui, ty::CAPTION, x0 + 16.0, y, &text, c);
    w
}

/// The player's halo: circular face, confidence ring, marks badge; dimmed while out of view.
pub fn player_avatar(ctx: &mut Ctx<'_>, p: &PlayerRecord, rc: Rect, cutout: Color) {
    let mut st = HaloStyle {
        confidence: p.suspicion,
        marks: marks_of(ctx.e, ctx.host, &p.key),
        present: p.present,
        cutout,
        ..HaloStyle::default()
    };
    if let Some(d) = p.detections.last() {
        let age = (ctx.now_ms - d.time_ms) / 1000.0;
        if (0.0..1.0).contains(&age) {
            st.pulse_at = ctx.ui.time - age;
        }
    }
    let id = mix_id(hash_bytes_seed(&p.key, 4242), vigil_ui::cpp::trunc_u64(rc.w * 10.0));
    player_halo(ctx.ui, ctx.host, id, &p.key, &p.name, rc, &st);
}

pub fn presence_label(e: &Engine, now_ms: f64, p: &PlayerRecord) -> String {
    if p.local {
        return "You".to_string();
    }
    if !e.in_this_game(p) {
        return "Earlier game".to_string();
    }
    if p.present {
        return if e.phase() == GamePhase::Queue { "In the queue" } else { "In this game" }.to_string();
    }
    format!("Left \u{b7} {}", ago_label(now_ms, p.last_seen_ms))
}

/// Name of the key bound to a Key setting.
pub fn key_label(settings: &Settings, key: &str) -> String {
    match settings.find(key) {
        Some(s) => key_name(s.i()),
        None => "None".to_string(),
    }
}

// ── Health ───────────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HealthLevel {
    Active,
    #[default]
    Standby,
    Degraded,
    Paused,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Health {
    pub level: HealthLevel,
    pub title: String,
    pub detail: String,
    pub issues: i32,
    /// What is wrong, each in a few words.
    pub problems: Vec<String>,
}

impl Health {
    fn wrong(&mut self, what: &str) {
        self.issues += 1;
        self.problems.push(what.to_string());
    }
}

pub fn compute_health(ctx: &mut Ctx<'_>) -> Health {
    let mut h = Health::default();
    let e = ctx.e;
    let rs = host::runtime_status(ctx.host);
    if rs.hosted {
        if !rs.present_hook {
            h.wrong("Render hook: not installed");
        }
        if !rs.input_hook {
            h.wrong("Input hook: missing");
        }
        if !rs.client_pump {
            h.wrong("Client pump: not running");
        }
        if rs.sampler_resolved {
            for s in &rs.signals {
                if !s.available {
                    h.wrong(&format!("{}: the game does not give it", s.name));
                }
            }
        }
    }
    let live = ctx.live();
    if host::runtime_status(ctx.host).server == host::REPLAY {
        h.level = HealthLevel::Paused;
        h.title = "Replay".into();
        h.detail = "Nothing is checked here".into();
    } else if !e.monitoring_enabled_in(&live) {
        h.level = HealthLevel::Paused;
        h.title = "Paused".into();
        h.detail = "Monitoring is turned off".into();
    } else if h.issues > 0 {
        h.level = HealthLevel::Degraded;
        h.title = "Needs attention".into();
        h.detail = format!("{}{} \u{b7} open Status", h.issues, if h.issues == 1 { " issue" } else { " issues" });
    } else if e.active() {
        h.level = HealthLevel::Active;
        h.title = "Monitoring".into();
        h.detail = game_name(e.phase(), e.context_detail());
    } else if e.phase() == GamePhase::Queue {
        h.level = HealthLevel::Standby;
        h.title = "In the queue".into();
        h.detail = "Checks start with the match".into();
    } else if e.phase() == GamePhase::PostGame {
        h.level = HealthLevel::Standby;
        h.title = "Game over".into();
        h.detail = "Checks paused until the next game".into();
    } else if !host::checks_here(ctx.host) {
        h.level = HealthLevel::Paused;
        h.title = "Not checking".into();
        h.detail = "Off on this server".into();
    } else {
        h.level = HealthLevel::Standby;
        h.title = "Standing by".into();
        h.detail = if !host::connected_to_hypixel(ctx.host) {
            // (The checks may run here: on a server, that is one where a fight says when.)
            let waits = !host::runtime_status(ctx.host).server.is_empty();
            if waits { "Waiting for a match" } else { "Not on Hypixel" }.into()
        } else {
            format!("{} \u{b7} waiting for a game", game_phase_name(e.phase()))
        };
    }
    h
}

/// What is being played, as the pages say it: `Match \u{b7} Bed Wars`. An SMP has no matches.
pub fn game_name(phase: GamePhase, mode: &[u8]) -> String {
    let (phase_name, mode_name) = (game_phase_name(phase), String::from_utf8_lossy(mode));
    match mode {
        b"" => phase_name.into(),
        b"SMP" if phase == GamePhase::Match => mode_name.into(),
        _ => format!("{phase_name} \u{b7} {mode_name}"),
    }
}

pub fn health_color(t: &Theme, l: HealthLevel) -> Color {
    match l {
        HealthLevel::Active => t.sev_clear,
        HealthLevel::Standby => t.accent,
        HealthLevel::Degraded => t.sev_notice,
        HealthLevel::Paused => t.text_faint,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_smp_has_no_matches() {
        assert_eq!(game_name(GamePhase::Match, b"Bed Wars"), "Match \u{b7} Bed Wars");
        assert_eq!(game_name(GamePhase::Match, b""), "Match");
        assert_eq!(game_name(GamePhase::Match, b"SMP"), "SMP");
        assert_eq!(game_name(GamePhase::Lobby, b"SMP"), "Lobby \u{b7} SMP");
    }

    #[test]
    fn a_chart_keeps_what_can_be_seen() {
        // 1000 points in 10 pixels, one spike in the seventh.
        let spike = 655;
        let y = |i: i32| if i == spike { 90.0 } else { (i % 3) as f32 };
        let points: Vec<Point> = (0..1000).map(|i| pt(i as f32 * 0.01, y(i))).collect();
        let kept = visible_points(&points, 1.0);
        assert!(kept.len() <= 40, "{} points", kept.len());
        assert!(kept.contains(&points[spike as usize]), "the spike");
        assert_eq!((kept.first(), kept.last()), (points.first(), points.last()));
        assert!(kept.is_sorted_by(|a, b| a.x < b.x), "from left to right, each once");
        // Points further apart than a pixel all stay.
        assert_eq!(visible_points(&points[..5], 1000.0), points[..5]);
        assert!(visible_points(&[], 1.0).is_empty());
    }
}
