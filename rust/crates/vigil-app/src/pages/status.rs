//! Is Vigil healthy? Injection and hooks, the detection engine, signals from
//! the game, services (utilities, chat, identity), data, diagnostics and a live runtime log.

use vigil_detection::clock::{stamp_compact, stamp_log};
use vigil_detection::matchtracker::game_phase_name;
use vigil_formats::storage;
use vigil_ui::anim::{ease, motion_level};
use vigil_ui::cpp::maxf;
use vigil_ui::font::{Align, type_ as ty};
use vigil_ui::gfx::Rect;
use vigil_ui::icons::{Icon, draw_icon, draw_logo};
use vigil_ui::widgets::{
    ButtonKind, Ui, begin_scroll, button, button_width, card, chip, chip_width, divider, end_scroll, format_duration,
    format_number, hash_id, hash_id_seed, icon_button, toggle,
};

use crate::common::{
    HealthLevel, checks_running, compute_health, game_name, health_color, in_beta, page_header, page_purpose,
    tick_cost_micros,
};
use crate::compatibility;
use crate::host::{self, CopyState, HostState, RuntimeStatus};
use crate::records::crt_local_time;
use crate::rows::format_setting_value;
use crate::settings::SettingType;
use crate::state::{Ctx, Page, tw, txt, txta};

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Ok,
    Warn,
    Off,
    Info,
}

fn status_row(ui: &mut Ui, x: f32, y: f32, w: f32, s: State, label: &str, value: &str) -> f32 {
    let t = ui.th();
    let c = match s {
        State::Ok => t.sev_clear,
        State::Warn => t.sev_notice,
        State::Off => t.text_faint,
        State::Info => t.accent,
    };
    ui.r.circle(x + 7.0, y + 8.0, 7.0, c.with_alpha(0.15));
    match s {
        State::Ok => draw_icon(&mut ui.r, Icon::Check, x + 1.0, y + 2.0, 12.0, c, 2.0),
        State::Warn => draw_icon(&mut ui.r, Icon::Warning, x + 1.0, y + 1.0, 12.0, c, 1.8),
        _ => ui.r.circle(x + 7.0, y + 8.0, 2.5, c),
    }
    let room = if value.is_empty() { w - 22.0 } else { maxf(w * 0.58, w - 32.0 - tw(ui, ty::SMALL, value)) };
    let label_w = txta(ui, ty::SMALL, x + 22.0, y, label, t.text, Align::Left, room);
    if !value.is_empty() {
        txta(ui, ty::SMALL, x + w, y, value, t.text_muted, Align::Right, w - 32.0 - label_w);
    }
    y + 26.0
}

fn system_card(ui: &mut Ui, rc: Rect, icon: Icon, title: &str) -> Rect {
    let t = ui.th();
    card(ui, rc, false, -1.0);
    draw_icon(&mut ui.r, icon, rc.x + 20.0, rc.y + 17.0, 16.0, t.text_muted, 1.6);
    txt(ui, ty::OVERLINE, rc.x + 44.0, rc.y + 19.0, title, t.text_faint);
    Rect::new(rc.x + 20.0, rc.y + 48.0, rc.w - 40.0, rc.h - 56.0)
}

fn yes_no(b: bool) -> &'static str {
    if b { "yes" } else { "no" }
}

fn thousands(n: u64) -> String {
    let mut s = n.to_string();
    let mut i = s.len() as i32 - 3;
    while i > 0 {
        s.insert(i as usize, ',');
        i -= 3;
    }
    s
}

fn engine_value(rs: &RuntimeStatus) -> String {
    if !rs.hosted {
        return "in game only".into();
    }
    match rs.engine.state {
        HostState::Running => "Rust".into(),
        HostState::Restarted => "Rust \u{b7} restarted".into(),
        HostState::Stopped => "stopped".into(),
        HostState::Unavailable => "unavailable".into(),
    }
}

/// Diagnostics *Engine view*: how the interface and the runtime see the engine. Both read it directly; there is no copy to
/// update or check.
fn view_value(rs: &RuntimeStatus) -> String {
    let s = &rs.engine;
    if !rs.hosted {
        return "in game only".into();
    }
    match s.state {
        HostState::Unavailable | HostState::Stopped => "off".into(),
        _ if s.queries == 0 => "direct".into(),
        _ => format!("direct \u{b7} {} reads", thousands(s.queries)),
    }
}

fn host_cost(s: &host::EngineInfo) -> String {
    format!(
        "{} ms avg, {} ms peak per frame",
        format_number(s.host_avg_micros / 1000.0, 3),
        format_number(s.host_peak_micros / 1000.0, 2)
    )
}

fn services_value(rs: &RuntimeStatus) -> String {
    let s = &rs.services;
    if !rs.hosted {
        return "in game only".into();
    }
    let events = s.calls.wrapping_add(s.sections);
    match s.state {
        HostState::Running => {
            if events == 0 {
                "Rust \u{b7} starting".into()
            } else {
                format!("Rust \u{b7} {} events \u{b7} verified", thousands(events))
            }
        }
        HostState::Restarted => "Rust \u{b7} restarted".into(),
        HostState::Stopped => "stopped".into(),
        HostState::Unavailable => "unavailable".into(),
    }
}

fn services_cost(s: &host::ServicesInfo) -> String {
    format!(
        "{} ms avg, {} ms peak per pump",
        format_number(s.avg_micros / 1000.0, 3),
        format_number(s.peak_micros / 1000.0, 2)
    )
}

/// Which interface draws (Diagnostics *Interface*).
fn interface_value(rs: &RuntimeStatus) -> String {
    if !rs.hosted {
        return "in game only".into();
    }
    if rs.interface.mode.is_empty() { "unknown".into() } else { rs.interface.mode.clone() }
}

fn local_now() -> vigil_detection::clock::Civil {
    let t = (vigil_detection::clock::system_epoch_ms() / 1000.0) as i64;
    crt_local_time().at(t).unwrap_or_default()
}

/// A plain-text report without player names (`buildDiagnosticsReport`).
pub fn build_diagnostics_report(ctx: &mut Ctx<'_>) -> String {
    let e = ctx.e;
    let rs = host::runtime_status(ctx.host);
    let hl = compute_health(ctx);
    let (version, build) = host::version(ctx.host);
    let mut r = String::new();
    let mut line = |s: &str| {
        r += s;
        r += "\r\n";
    };
    line("Vigil diagnostics report");
    line(&format!("Generated {}", stamp_log(&local_now())));
    line(&format!(
        "Version {version} (build {build}){}",
        if rs.hosted {
            format!(" \u{b7} runtime {} (build {})", rs.runtime_version, rs.runtime_build)
        } else {
            " \u{b7} preview harness".into()
        }
    ));
    line(&format!("Health: {} \u{2014} {}", hl.title, hl.detail));
    line("");
    line("[Game & hooks]");
    if rs.hosted {
        line(&format!(
            "{} in {} ({}) \u{b7} uptime {} \u{b7} JVM attached {} \u{b7} client pump {}",
            rs.place.edition(),
            rs.game(),
            rs.tested().name,
            format_duration(rs.uptime_sec),
            yes_no(rs.jvm_attached),
            if rs.client_pump { format!("{}/s", format_number(rs.pumps_per_second, 0)) } else { "no".into() }
        ));
        line(&format!(
            "render hook {} \u{b7} input hook {} \u{b7} menu host {}",
            if rs.present_hook {
                format!("{} slot(s), {} fps", rs.present_slots, format_number(rs.frames_per_second, 0))
            } else {
                "no".into()
            },
            yes_no(rs.input_hook),
            if rs.menu_host { "ready" } else { "created on open" }
        ));
        line(&format!(
            "world hook {} \u{b7} server {}{}",
            if !rs.world_hook_wanted {
                "not needed yet"
            } else if rs.world_hook {
                "installed"
            } else {
                "retrying"
            },
            if rs.server.is_empty() { "none" } else { &rs.server },
            if rs.hypixel { " (Hypixel)" } else { "" }
        ));
        line(&format!("compatibility ({}): {}", compatibility::current().updated(), rs.tested().in_full()));
    } else {
        line("preview (simulated)");
    }
    line("");
    line("[Engine]");
    let cfg = ctx.live();
    let (enabled, trial) = checks_running(e, &cfg);
    let st = e.stats();
    let (tick_avg, tick_peak) = tick_cost_micros(st.avg_tick_micros, st.peak_tick_micros);
    let detail = e.context_detail();
    line(&format!(
        "monitoring {} \u{b7} phase {}{} \u{b7} checks {}/{}{}",
        if e.monitoring_enabled_in(&cfg) { "on" } else { "paused" },
        game_phase_name(e.phase()),
        if detail.is_empty() { String::new() } else { format!(" ({})", String::from_utf8_lossy(detail)) },
        enabled,
        e.checks().len(),
        if trial > 0 { format!(" ({trial} in beta)") } else { String::new() }
    ));
    line(&format!(
        "tick {} ms avg, {} ms peak \u{b7} players {} \u{b7} NPCs ignored {} \u{b7} stalls {} \u{b7} skipped ticks {} \u{b7} combat events {}",
        format_number(tick_avg / 1000.0, 2),
        format_number(tick_peak / 1000.0, 1),
        st.tracked_players,
        st.filtered_entities,
        st.stalls,
        st.skipped_ticks,
        st.combat_events
    ));
    line(&format!(
        "session: {} players, {} observations, {} detections, matches {}",
        e.session().players().len(),
        e.session().total_evidence(),
        e.session().total_detections(),
        e.match_tracker().match_count()
    ));
    line("");
    line("[Signals]");
    if rs.signals.is_empty() {
        line(if rs.hosted { "not resolved yet (no world loaded)" } else { "simulated" });
    }
    for s in &rs.signals {
        line(&format!("{}{}  (feeds {})", if s.available { "  ok       " } else { "  MISSING  " }, s.name, s.feeds));
    }
    if rs.bindings_total > 0 {
        line(&format!(
            "bindings: {} total, {} missing, {} via obfuscated fallback names",
            rs.bindings_total, rs.bindings_missing, rs.bindings_obfuscated
        ));
        for n in &rs.binding_notes {
            line(&format!("  {n}"));
        }
    }
    line(&format!(
        "chat reader {}",
        if rs.hosted {
            if rs.chat_reader { format!("yes, {} lines", rs.chat_lines) } else { "unavailable".into() }
        } else {
            "preview".into()
        }
    ));
    line("");
    line("[Rust engine]");
    {
        let s = &rs.engine;
        line(&format!(
            "state: {}{}",
            engine_value(&rs),
            if s.reason.is_empty() { String::new() } else { format!(" ({})", s.reason) }
        ));
        if rs.hosted && s.state != HostState::Unavailable {
            line(&format!("frames {} \u{b7} restarts {}", s.frames, s.restarts));
            line(&format!("runtime queries: {} \u{b7} host {}", s.queries, host_cost(s)));
        }
        if rs.hosted && !s.build_info.is_empty() {
            line(&format!("library {} \u{b7} ABI {}", s.build_info, s.abi));
        }
    }
    line("");
    line("[Rust services]");
    {
        let s = &rs.services;
        line(&format!(
            "state: {}{}",
            services_value(&rs),
            if s.reason.is_empty() { String::new() } else { format!(" ({})", s.reason) }
        ));
        if rs.hosted && s.state != HostState::Unavailable {
            line(&format!(
                "restarts {} \u{b7} utility calls {} \u{b7} identity sections {} \u{b7} views checked {} \u{b7} requests {} \u{b7} {}",
                s.restarts,
                s.calls,
                s.sections,
                s.view_checks,
                s.requests,
                services_cost(s)
            ));
        }
        if rs.hosted && !s.build_info.is_empty() {
            line(&format!("library {} \u{b7} ABI {}", s.build_info, s.abi));
        }
    }
    line("");
    line("[Interface]");
    {
        let s = &rs.interface;
        line(&format!(
            "mode: {}{}",
            interface_value(&rs),
            if s.reason.is_empty() { String::new() } else { format!(" ({})", s.reason) }
        ));
        if rs.hosted {
            line(&format!(
                "frames {} \u{b7} {} ms avg, {} ms peak per frame",
                s.frames,
                format_number(s.avg_micros / 1000.0, 3),
                format_number(s.peak_micros / 1000.0, 2)
            ));
        }
    }
    line("");
    line("[Records & data]");
    let marks = e.marks();
    line(&format!(
        "{} confirmed \u{b7} {} watching \u{b7} {} exempt{}",
        marks.confirmed_count(),
        marks.watched_count() - marks.confirmed_count(),
        marks.exempt_count(),
        if marks.read_only() {
            format!(" \u{b7} {}", String::from_utf8_lossy(marks.load_note()))
        } else {
            String::new()
        }
    ));
    line("");
    line("[Settings changed from defaults]");
    let mut changed = 0;
    for s in ctx.settings.all() {
        if s.is_default() || s.group.is_empty() {
            continue;
        }
        if s.ty == SettingType::Text {
            line(&format!("  {} = (text, not included)", s.key));
            changed += 1;
            continue;
        }
        let v = if s.ty == SettingType::Bool {
            (if s.b() { "on" } else { "off" }).to_string()
        } else if s.ty == SettingType::Choice && s.i() >= 0 && (s.i() as usize) < s.choices.len() {
            s.choices[s.i() as usize].clone()
        } else {
            format_setting_value(s, s.value)
        };
        line(&format!("  {} = {v}", s.key));
        changed += 1;
    }
    if changed == 0 {
        line("  none");
    }
    line("");
    line("[Recent runtime log] (detection lines omitted: they name players)");
    for l in host::log_recent(ctx.host, 60) {
        if l.contains("  detections  ") {
            continue;
        }
        line(&format!("  {l}"));
    }
    r
}

fn diagnostics_card(ctx: &mut Ctx<'_>, x: f32, y: f32, w: f32) -> f32 {
    let t = ctx.ui.th();
    let rs = host::runtime_status(ctx.host);
    let (version, build) = host::version(ctx.host);
    let c = Rect::new(x, y, w, 230.0);
    let ui = &mut *ctx.ui;
    card(ui, c, false, -1.0);
    draw_icon(&mut ui.r, Icon::Pulse, c.x + 20.0, c.y + 17.0, 16.0, t.text_muted, 1.6);
    txt(ui, ty::OVERLINE, c.x + 44.0, c.y + 19.0, "DIAGNOSTICS", t.text_faint);
    txta(
        ui,
        ty::CAPTION,
        c.r() - 22.0,
        c.y + 18.0,
        "for bug reports and live validation",
        t.text_faint,
        Align::Right,
        0.0,
    );
    let mut ry = c.y + 48.0;
    let (cx, cw) = (c.x + 20.0, c.w * 0.5 - 30.0);
    let edition = if rs.hosted { rs.place.edition() } else { "Version" };
    ry = status_row(ui, cx, ry, cw, State::Info, edition, &format!("{version} \u{b7} build {build}"));
    if rs.hosted && rs.bindings_total > 0 {
        let bs = if rs.bindings_missing > 0 { State::Warn } else { State::Ok };
        let v = format!(
            "{}/{}{}",
            rs.bindings_total - rs.bindings_missing,
            rs.bindings_total,
            if rs.bindings_obfuscated != 0 {
                format!(" \u{b7} {} via fallback", rs.bindings_obfuscated)
            } else {
                String::new()
            }
        );
        status_row(ui, cx, ry, cw, bs, "Game bindings", &v);
        let mut tip = "Members of Minecraft that Vigil reads.".to_string();
        for n in rs.binding_notes.iter().take(12) {
            tip += "\n";
            tip += n;
        }
        ui.tooltip(hash_id("diag-bindings"), &Rect::new(cx, ry - 4.0, cw, 24.0), tip);
        ry += 26.0;
    } else {
        ry = status_row(
            ui,
            cx,
            ry,
            cw,
            State::Off,
            "Game bindings",
            if rs.hosted { "resolved when a world loads" } else { "preview" },
        );
    }
    {
        let s = &rs.engine;
        let est = if !rs.hosted {
            State::Off
        } else if s.state == HostState::Running {
            State::Ok
        } else {
            State::Warn
        };
        status_row(ui, cx, ry, cw, est, "Engine", &engine_value(&rs));
        let mut tip = match s.state {
            HostState::Running => "Vigil runs on its Rust engine.".to_string(),
            HostState::Restarted => {
                "The Rust engine failed and a fresh one took over with a new session. Your records are kept.".to_string()
            }
            HostState::Stopped => {
                "The Rust engine stopped after failing again: no detection until the game restarts. Your records are kept.".to_string()
            }
            HostState::Unavailable => {
                "The Rust engine could not start: no detection until the game restarts. Your records are kept.".to_string()
            }
        };
        if !rs.hosted {
            tip = "Vigil runs on its Rust engine (in game).".into();
        }
        if rs.hosted && !s.reason.is_empty() {
            tip += &format!("\n{}", s.reason);
        }
        if rs.hosted && s.state != HostState::Unavailable {
            tip += &format!("\n{} frames", thousands(s.frames));
        }
        if !s.build_info.is_empty() && rs.hosted {
            tip += &format!("\n{}", s.build_info);
        }
        ui.tooltip(hash_id("diag-engine"), &Rect::new(cx, ry - 4.0, cw, 24.0), tip);
        ry += 26.0;
    }
    {
        let s = &rs.engine;
        let st = if !rs.hosted || matches!(s.state, HostState::Unavailable | HostState::Stopped) {
            State::Off
        } else {
            State::Ok
        };
        status_row(ui, cx, ry, cw, st, "Engine view", &view_value(&rs));
        let mut tip = "What you see is read directly from the Rust engine, between its calls. The game's chat alerts, match briefing and highlight read it through the runtime's queries.".to_string();
        if rs.hosted && !matches!(s.state, HostState::Unavailable | HostState::Stopped) {
            tip += &format!("\n{} runtime queries \u{b7} host {}", thousands(s.queries), host_cost(s));
        }
        ui.tooltip(hash_id("diag-view"), &Rect::new(cx, ry - 4.0, cw, 24.0), tip);
        ry += 26.0;
    }
    {
        let s = &rs.services;
        let st = if !rs.hosted {
            State::Off
        } else if s.state == HostState::Running && s.calls.wrapping_add(s.sections) == 0 {
            State::Info
        } else if s.state == HostState::Running {
            State::Ok
        } else {
            State::Warn
        };
        status_row(ui, cx, ry, cw, st, "Services", &services_value(&rs));
        let mut tip = match s.state {
            HostState::Running => "Vigil's utilities and identity tools run on their Rust implementation. What the identity tools show is a copy of its state, checked after every change.".to_string(),
            HostState::Restarted => "The Rust utilities and identity tools failed and fresh ones took over. Players are looked up again as they are seen.".to_string(),
            HostState::Stopped => "The Rust utilities and identity tools stopped after failing again: they are off until the game restarts.".to_string(),
            HostState::Unavailable => "The Rust utilities and identity tools could not start: they are off until the game restarts.".to_string(),
        };
        if !rs.hosted {
            tip = "Vigil's utilities and identity tools run on their Rust implementation (in game).".into();
        }
        if rs.hosted && !s.reason.is_empty() {
            tip += &format!("\n{}", s.reason);
        }
        if rs.hosted && s.state != HostState::Unavailable {
            tip += &format!(
                "\n{} utility calls, {} identity sections ({} views checked), {} requests \u{b7} {} ms per pump",
                thousands(s.calls),
                thousands(s.sections),
                thousands(s.view_checks),
                thousands(s.requests),
                format_number(s.avg_micros / 1000.0, 3)
            );
        }
        ui.tooltip(hash_id("diag-services"), &Rect::new(cx, ry - 4.0, cw, 24.0), tip);
        ry += 26.0;
    }
    {
        // The interface's state. Stopped and Unavailable never show here (there is no interface to draw this page); they are in
        // the log and in chat.
        let s = &rs.interface;
        let st = if !rs.hosted {
            State::Off
        } else if s.mode == "Rust" {
            State::Ok
        } else {
            State::Warn
        };
        status_row(ui, cx, ry, cw, st, "Interface", &interface_value(&rs));
        let mut tip = if !rs.hosted {
            "Vigil's interface (in game).".to_string()
        } else if s.mode == "Rust" {
            "Vigil's interface is running.".to_string()
        } else if s.mode.starts_with("Rust") {
            "Vigil's interface failed once and was restarted. If it fails again it stops for the rest of this game \
             start; detection, chat alerts and the highlight continue."
                .to_string()
        } else {
            "Vigil's interface is not running.".to_string()
        };
        if rs.hosted && !s.reason.is_empty() {
            tip += &format!("\n{}", s.reason);
        }
        if rs.hosted {
            tip += &format!(
                "\n{} frames \u{b7} {} ms per frame",
                thousands(s.frames),
                format_number(s.avg_micros / 1000.0, 3)
            );
        }
        ui.tooltip(hash_id("diag-interface"), &Rect::new(cx, ry - 4.0, cw, 24.0), tip);
    }

    // Actions (right column).
    let bx = c.x + c.w * 0.5 + 10.0;
    let mut by = c.y + 46.0;
    let b1 = button_width(ui, "Copy report", true);
    if button(
        ui,
        hash_id("diag-copy"),
        Rect::new(bx, by, b1, 32.0),
        "Copy report",
        ButtonKind::Secondary,
        Some(Icon::Copy),
    ) {
        let report = build_diagnostics_report(ctx);
        vigil_ui::sys::copy_to_clipboard(report.as_bytes());
        ctx.state.diag_note = "Report copied. Paste it into your bug report.".into();
        ctx.state.diag_note_at = ctx.ui.time;
    }
    let ui = &mut *ctx.ui;
    let b2 = button_width(ui, "Save report", true);
    if button(
        ui,
        hash_id("diag-save"),
        Rect::new(bx + b1 + 8.0, by, b2, 32.0),
        "Save report",
        ButtonKind::Ghost,
        Some(Icon::Save),
    ) {
        let dir = std::path::PathBuf::from(host::data_directory(ctx.host)).join("diagnostics");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join(format!("report-{}.txt", stamp_compact(&local_now())));
        let report = build_diagnostics_report(ctx);
        let ok = std::fs::write(&file, report.as_bytes()).is_ok();
        ctx.state.diag_note = if ok {
            format!(
                "Saved {} in the diagnostics folder.",
                file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
            )
        } else {
            "The report could not be saved.".into()
        };
        ctx.state.diag_note_at = ctx.ui.time;
    }
    by += 42.0;
    let ui = &mut *ctx.ui;
    let fresh = ui.time - ctx.state.diag_note_at < 5.0;
    let note = if fresh {
        ctx.state.diag_note.clone()
    } else {
        "Reports never include player names, keys or your notes.".to_string()
    };
    ui.fonts.draw_wrapped(
        &mut ui.r,
        &ty::CAPTION,
        bx,
        by,
        c.r() - 20.0 - bx,
        &note,
        if fresh { t.sev_clear } else { t.text_faint },
        3.0,
        2,
    );
    c.h
}

/// Records what Vigil sees, and makes a copy of it that can be given away. Its height, with the gap below; 0 outside of the game.
fn recording_card(ctx: &mut Ctx<'_>, x: f32, y: f32, w: f32) -> f32 {
    let t = ctx.ui.th();
    let ti = host::trace_info(ctx.host);
    if !ti.supported {
        return 0.0;
    }
    let ui = &mut *ctx.ui;
    let working = matches!(ti.copy, CopyState::Working(_));
    let record = if ti.active { "Stop recording" } else { "Record this session" };
    let send = "Make a copy to send";
    let (b1, b2, folder) = (button_width(ui, record, true), button_width(ui, send, true), 34.0);
    let buttons = b1 + b2 + folder + 16.0;
    // Below the words where the window is narrow.
    let beside = w - buttons - 60.0 > 300.0;
    let words = if beside { w - buttons - 60.0 } else { w - 40.0 };
    let (title, note, color) = if ti.active {
        let minutes = format_duration(f64::from(ti.frames) / 20.0);
        let mb = format_number(ti.bytes as f64 / (1024.0 * 1024.0), 1);
        ("Recording", format!("{minutes} \u{b7} {mb} MB. Play as usual, and stop when you are done."), t.text_muted)
    } else {
        match &ti.copy {
            CopyState::Working(percent) => ("Making the copy", format!("{percent} %"), t.text_muted),
            CopyState::Done(_) if ctx.state.copied_names => (
                "Your copy is ready",
                "The names of all players are in it: send it only to somebody you trust with them, not to a public page. Open the folder for the \
                 zip file, and say who cheated."
                    .to_string(),
                t.sev_clear,
            ),
            CopyState::Done(_) => (
                "Your copy is ready",
                "Open the folder and attach the zip file to an issue on Vigil's GitHub page, or send it to whoever asked for it. \
                 Say who cheated by their number: \u{201c}who is who\u{201d} beside it is for you alone."
                    .to_string(),
                t.sev_clear,
            ),
            CopyState::Failed(why) => ("The copy could not be made", why.clone(), t.sev_notice),
            CopyState::Idle => (
                "Help improve the checks",
                "Record a session and send a copy of it. The copy holds no chat, and names only if you want. Vigil sends nothing itself."
                    .to_string(),
                t.text_muted,
            ),
        }
    };
    let fresh = ui.time - ctx.state.record_note_at < 5.0;
    let (note, color) = if fresh { (ctx.state.record_note.to_string(), t.sev_notice) } else { (note, color) };
    let lines = ui.fonts.wrap(&ty::CAPTION, &note, words).len() as f32;
    let text_h = 24.0 + lines * (ty::CAPTION.size + 5.0);
    let above = if beside { f32::max(76.0, text_h + 32.0) } else { text_h + 32.0 + 42.0 };
    let h = above + 44.0;
    let c = Rect::new(x, y, w, h);
    card(ui, c, false, -1.0);
    let top = if beside { c.y + (above - text_h) * 0.5 } else { c.y + 16.0 };
    txt(ui, ty::BODY_STRONG, c.x + 20.0, top, title, t.text);
    ui.fonts.draw_wrapped(&mut ui.r, &ty::CAPTION, c.x + 20.0, top + 24.0, words, &note, color, 3.0, 0);
    let by = if beside { c.y + above * 0.5 - 16.0 } else { c.y + above - 48.0 };
    let mut bx = if beside { c.r() - 20.0 - buttons } else { c.x + 20.0 };
    let (kind, icon) = if ti.active { (ButtonKind::Danger, Icon::Close) } else { (ButtonKind::Secondary, Icon::Dot) };
    if button(ui, hash_id("record"), Rect::new(bx, by, b1, 32.0), record, kind, Some(icon)) {
        host::set_trace_recording(ctx.host, !ti.active);
    }
    let limit = |key: &str| ctx.settings.find(key).map_or(0, |s| s.i());
    ctx.ui.tooltip(
        hash_id("record-tip"),
        &Rect::new(bx, by, b1, 32.0),
        format!(
            "Records what Vigil sees: positions, hits, items and the chat. It stays on your computer. It stops by itself after {} minutes or \
             {} MB; Settings \u{203a} Data changes that.",
            limit("data.recordMinutes"),
            limit("data.recordSize"),
        ),
    );
    bx += b1 + 8.0;
    let kind = if ti.active || working { ButtonKind::Ghost } else { ButtonKind::Secondary };
    let last = button(ctx.ui, hash_id("record-send"), Rect::new(bx, by, b2, 32.0), send, kind, Some(Icon::Copy));
    let b3 = button_width(ctx.ui, "Copy all", true);
    let at = Rect::new(c.r() - 20.0 - b3, c.y + above + 2.0, b3, 32.0);
    let all = button(ctx.ui, hash_id("record-send-all"), at, "Copy all", kind, Some(Icon::Copy));
    ctx.ui.tooltip(
        hash_id("record-send-all-tip"),
        &at,
        "One file with every recording that is on your computer.".into(),
    );
    if (last || all) && !working {
        let names = ctx.state.copy_names;
        if host::copy_trace(ctx.host, names, all) {
            ctx.state.copied_names = names;
        } else {
            ctx.state.record_note = if ti.active { "Stop the recording first." } else { "There is no recording yet." };
            ctx.state.record_note_at = ctx.ui.time;
        }
    }
    ctx.ui.tooltip(
        hash_id("record-send-tip"),
        &Rect::new(bx, by, b2, 32.0),
        if ctx.state.copy_names {
            "Makes a small copy of your last recording, with the players' names. The chat is left out."
        } else {
            "Makes a small copy of your last recording: names become Player1, Player2 and so on, and the chat is left out."
        }
        .to_string(),
    );
    bx += b2 + 8.0;
    let at = Rect::new(bx, by + 1.0, 30.0, 30.0);
    if icon_button(ctx.ui, hash_id("record-folder"), at, Icon::Folder, "Open the folder with the recordings", false) {
        let chosen = ctx.settings.find(storage::TRACES.0).map_or(String::new(), |s| s.text.clone());
        let mut dir =
            storage::place(std::path::Path::new(&host::data_directory(ctx.host)), &chosen, storage::TRACES.1).0;
        if let CopyState::Done(copy) = &ti.copy {
            dir = std::path::Path::new(copy).parent().map_or(dir, std::path::Path::to_path_buf);
        }
        let _ = std::fs::create_dir_all(&dir);
        host::open_folder(ctx.host, &dir.to_string_lossy());
    }
    // What the copy holds, for the next one that is made.
    let (names, ui) = (ctx.state.copy_names, &mut *ctx.ui);
    let (id, ty_) = (hash_id("record-names"), c.y + above + 2.0);
    divider(ui, c.x + 20.0, c.r() - 20.0, ty_ - 2.0);
    let what = "Player names in the copy";
    let ww = txt(ui, ty::SMALL, c.x + 66.0, ty_ + 9.0, what, if names { t.text } else { t.text_muted });
    let says = if names { "Everybody who gets the copy can read them." } else { "Off: everybody is a number in it." };
    let sx = c.x + 66.0 + ww + 14.0;
    txta(
        ui,
        ty::CAPTION,
        sx,
        ty_ + 10.0,
        says,
        if names { t.sev_notice } else { t.text_faint },
        Align::Left,
        c.r() - 32.0 - b3 - sx,
    );
    if toggle(ui, id, Rect::new(c.x + 20.0, ty_ + 6.0, 38.0, 22.0), names) {
        ctx.state.copy_names = !names;
    }
    h + 14.0
}

pub fn draw(ctx: &mut Ctx<'_>, area: Rect) {
    let t = ctx.ui.th();
    let e = ctx.e;
    let rs = host::runtime_status(ctx.host);
    let top = page_header(ctx.ui, area, "Status", page_purpose(Page::Status));
    let hl = compute_health(ctx);
    let (version, _) = host::version(ctx.host);

    let sid = hash_id("status-scroll");
    let view = Rect::new(area.x, top, area.w, area.b() - top);
    let off = begin_scroll(ctx.ui, sid, view);
    let mut y = top + off;
    let w = area.w - 8.0;

    // ── Hero ──
    {
        let ui = &mut *ctx.ui;
        let hero = Rect::new(area.x, y, w, 104.0);
        card(ui, hero, false, -1.0);
        let hc = health_color(&t, hl.level);
        let badge = Rect::new(hero.x + 22.0, hero.y + 22.0, 60.0, 60.0);
        ui.r.round_rect(badge, 16.0, hc.with_alpha(0.13));
        if motion_level() > 0.01 && hl.level == HealthLevel::Active {
            let k = ((ui.time % 2.4) / 2.4) as f32;
            ui.r.round_rect_stroke(
                badge.inset(-8.0 * ease::out_cubic(k)),
                16.0 + 8.0 * k,
                1.5,
                hc.with_alpha(0.3 * (1.0 - k)),
            );
        }
        draw_logo(&mut ui.r, badge.x + 14.0, badge.y + 14.0, 32.0, hc, t.text);
        let title = match hl.level {
            HealthLevel::Active => "Vigil is running correctly",
            HealthLevel::Standby => "Vigil is running and standing by",
            HealthLevel::Degraded => "Vigil is running with issues",
            HealthLevel::Paused => "Monitoring is paused",
        };
        txt(ui, ty::HEADING, badge.r() + 18.0, hero.y + 22.0, title, t.text);
        let edition = if rs.hosted { rs.place.edition() } else { "version" };
        let mut sub = format!("{} \u{b7} {edition} {version}", hl.detail);
        if rs.hosted {
            sub += &format!(" \u{b7} up {}", format_duration(rs.uptime_sec));
        } else {
            sub += " \u{b7} preview";
        }
        txta(ui, ty::SMALL, badge.r() + 18.0, hero.y + 58.0, &sub, t.text_muted, Align::Left, hero.w - 340.0);
        if hl.level == HealthLevel::Paused {
            if let Some(mon) = ctx.settings.index_of("general.monitoring") {
                if button(
                    ui,
                    hash_id("status-resume"),
                    Rect::new(hero.r() - 190.0, hero.cy() - 17.0, 170.0, 34.0),
                    "Resume monitoring",
                    ButtonKind::Primary,
                    Some(Icon::Play),
                ) {
                    ctx.settings.set(ctx.host, mon, 1.0);
                }
            }
        } else {
            let issues = if hl.issues == 0 {
                "No issues".to_string()
            } else {
                format!("{}{}", hl.issues, if hl.issues == 1 { " issue" } else { " issues" })
            };
            let cwid = chip_width(ui, &issues);
            chip(
                ui,
                Rect::new(hero.r() - 22.0 - cwid, hero.cy() - 11.0, cwid, 22.0),
                &issues,
                if hl.issues != 0 { t.sev_notice } else { t.sev_clear },
                false,
            );
        }
        y += hero.h + 14.0;
    }
    y += recording_card(ctx, area.x, y, w);

    // Six cards: three beside each other, two in a narrow window.
    let gap = 14.0f32;
    let columns = if (w - gap * 2.0) / 3.0 < 276.0 { 2 } else { 3 };
    let cw = (w - gap * (columns - 1) as f32) / columns as f32;
    // The second row has the utilities: the chat reader, eight of them, and the lobby.
    let (ch, tall) = (246.0f32, 314.0f32);
    let cards_y = y;
    let place = |i: i32| {
        let (col, row) = ((i % columns) as f32, (i / columns) as f32);
        let below = if row > 1.0 { tall - ch } else { 0.0 };
        let h = if row == 1.0 { tall } else { ch };
        Rect::new(area.x + (cw + gap) * col, cards_y + (ch + gap) * row + below, cw, h)
    };
    {
        let ui = &mut *ctx.ui;
        let inr = system_card(ui, place(0), Icon::Plug, "GAME & HOOKS");
        let mut ry = inr.y;
        if !rs.hosted {
            ry = status_row(ui, inr.x, ry, inr.w, State::Info, "Preview harness", "simulated");
            ui.fonts.draw_wrapped(
                &mut ui.r,
                &ty::CAPTION,
                inr.x,
                ry + 4.0,
                inr.w,
                "In the game this card shows the JVM attachment, the client pump, the render and input hooks, and the menu host screen.",
                t.text_faint,
                3.0,
                0,
            );
        } else {
            if rs.jvm_attached {
                let tested = rs.tested();
                let state = if tested.broken {
                    State::Warn
                } else if tested.good {
                    State::Ok
                } else {
                    State::Info
                };
                let row = Rect::new(inr.x, ry, inr.w, 20.0);
                ui.tooltip(hash_id("status-compatibility"), &row, tested.in_full());
                ry = status_row(ui, inr.x, ry, inr.w, state, &rs.place.game_in_short(), &tested.name);
            } else {
                ry = status_row(ui, inr.x, ry, inr.w, State::Warn, "Game", "not attached");
            }
            ry = status_row(
                ui,
                inr.x,
                ry,
                inr.w,
                if rs.client_pump { State::Ok } else { State::Warn },
                "Client pump",
                &if rs.client_pump {
                    format!("{} / s", format_number(rs.pumps_per_second, 0))
                } else {
                    "not running".into()
                },
            );
            ry = status_row(
                ui,
                inr.x,
                ry,
                inr.w,
                if rs.present_hook { State::Ok } else { State::Warn },
                "Render hook",
                &if rs.present_hook {
                    format!(
                        "{} slot{} \u{b7} {} fps",
                        rs.present_slots,
                        if rs.present_slots == 1 { "" } else { "s" },
                        format_number(rs.frames_per_second, 0)
                    )
                } else {
                    "not installed".into()
                },
            );
            ry = status_row(
                ui,
                inr.x,
                ry,
                inr.w,
                if rs.input_hook { State::Ok } else { State::Warn },
                "Input hook",
                match rs.input_hook {
                    true if cfg!(windows) => "window procedure",
                    true => "from the game",
                    false => "missing",
                },
            );
            ry = status_row(
                ui,
                inr.x,
                ry,
                inr.w,
                if rs.menu_host { State::Ok } else { State::Off },
                "Menu host screen",
                if rs.menu_host { "ready" } else { "created on open" },
            );
            ry = status_row(
                ui,
                inr.x,
                ry,
                inr.w,
                if !rs.world_hook_wanted {
                    State::Off
                } else if rs.world_hook {
                    State::Ok
                } else {
                    State::Warn
                },
                "World render hook",
                if !rs.world_hook_wanted {
                    "when needed"
                } else if rs.world_hook {
                    "Suspect Highlight"
                } else {
                    "retrying"
                },
            );
            status_row(
                ui,
                inr.x,
                ry,
                inr.w,
                if rs.hypixel { State::Ok } else { State::Info },
                "Server",
                if rs.server.is_empty() { "not connected" } else { &rs.server },
            );
        }
    }
    {
        let cfg = ctx.live();
        let ui = &mut *ctx.ui;
        let inr = system_card(ui, place(1), Icon::Chip, "DETECTION ENGINE");
        let (enabled, trial) = checks_running(e, &cfg);
        let st = e.stats();
        let (tick_avg, tick_peak) = tick_cost_micros(st.avg_tick_micros, st.peak_tick_micros);
        let mut ry = inr.y;
        let mon = e.monitoring_enabled_in(&cfg);
        ry = status_row(
            ui,
            inr.x,
            ry,
            inr.w,
            if mon { State::Ok } else { State::Off },
            "Monitoring",
            if mon { "on" } else { "paused" },
        );
        let phase = game_name(e.phase(), e.context_detail());
        ry = status_row(
            ui,
            inr.x,
            ry,
            inr.w,
            if e.active() { State::Ok } else { State::Info },
            "Game phase",
            &format!(
                "{phase}{}",
                if e.active() {
                    ""
                } else if e.recording() {
                    " \u{b7} listing only"
                } else {
                    " \u{b7} idle"
                }
            ),
        );
        ry = status_row(
            ui,
            inr.x,
            ry,
            inr.w,
            if enabled > 0 { State::Ok } else { State::Warn },
            "Checks enabled",
            &format!(
                "{enabled} of {}{}",
                e.checks().len(),
                if trial > 0 { format!(" \u{b7} {}", in_beta(enabled, trial)) } else { String::new() }
            ),
        );
        ry = status_row(
            ui,
            inr.x,
            ry,
            inr.w,
            if tick_avg < 2000.0 { State::Ok } else { State::Warn },
            "Tick cost (avg / peak)",
            &format!("{} / {} ms", format_number(tick_avg / 1000.0, 2), format_number(tick_peak / 1000.0, 1)),
        );
        ry = status_row(
            ui,
            inr.x,
            ry,
            inr.w,
            State::Info,
            "Players \u{b7} NPCs ignored",
            &format!("{} \u{b7} {}", st.tracked_players, st.filtered_entities),
        );
        let skipped = if st.skipped_ticks < 200 { State::Info } else { State::Warn };
        if rs.combat.is_empty() {
            ry = status_row(ui, inr.x, ry, inr.w, State::Info, "Server stalls skipped", &st.stalls.to_string());
            status_row(ui, inr.x, ry, inr.w, skipped, "Skipped ticks", &st.skipped_ticks.to_string());
        } else {
            let row = Rect::new(inr.x, ry, inr.w, 20.0);
            ui.tooltip(hash_id("status-combat"), &row, rs.combat_why.clone());
            ry = status_row(ui, inr.x, ry, inr.w, State::Info, "Combat rules", &rs.combat);
            let both = format!("{} \u{b7} {}", st.stalls, st.skipped_ticks);
            status_row(ui, inr.x, ry, inr.w, skipped, "Server stalls \u{b7} skipped ticks", &both);
        }
    }
    {
        let ui = &mut *ctx.ui;
        let inr = system_card(ui, place(2), Icon::Pulse, "SIGNALS FROM THE GAME");
        let mut ry = inr.y;
        if rs.signals.is_empty() {
            ry = status_row(
                ui,
                inr.x,
                ry,
                inr.w,
                State::Info,
                if rs.hosted { "Waiting for the game world" } else { "Simulated signals" },
                "",
            );
        }
        for s in &rs.signals {
            if s.available || ry > inr.b() - 10.0 {
                continue;
            }
            ry = status_row(
                ui,
                inr.x,
                ry,
                inr.w,
                if rs.sampler_resolved { State::Warn } else { State::Off },
                &s.name,
                &format!("feeds {}", s.feeds),
            );
        }
        // Two columns, each as wide as its longest name where both fit beside each other.
        let mut widths = [0.0f32; 2];
        for (n, s) in rs.signals.iter().filter(|s| s.available).enumerate() {
            widths[n % 2] = maxf(widths[n % 2], tw(ui, ty::SMALL, &s.name) + 23.0);
        }
        let even = (inr.w - 12.0) * 0.5;
        let spare = inr.w - 12.0 - widths[0] - widths[1];
        let first = if widths[0] > even || widths[1] > even { widths[0] + maxf(spare, 0.0) * 0.5 } else { even };
        let columns = [(inr.x, first), (inr.x + first + 12.0, inr.w - 12.0 - first)];
        let mut col = 0;
        for s in &rs.signals {
            if !s.available {
                continue;
            }
            if ry > inr.b() - 10.0 {
                break;
            }
            let (cx, col_w) = columns[col];
            status_row(ui, cx, ry, col_w, State::Ok, &s.name, "");
            if !s.feeds.is_empty() {
                ui.tooltip(
                    hash_id_seed("sig", hash_id(&s.name)),
                    &Rect::new(cx, ry - 4.0, col_w, 24.0),
                    format!("Feeds {}", s.feeds),
                );
            }
            col += 1;
            if col == 2 {
                col = 0;
                ry += 26.0;
            }
        }
    }

    {
        let live = host::live_state(ctx.host);
        let on = |k: &str| ctx.settings.find(k).map(|s| s.b());
        let list = [
            ("Auto Who", on("utilities.autoWho")),
            ("Fast Buy", on("utilities.fastBuy")),
            ("Party Detector", on("utilities.partyChat")),
            ("Party Queue Detector", on("utilities.partyQueue")),
            ("Auto GLHF", on("utilities.autoGlhf")),
            ("Auto GG", on("utilities.autoGg")),
            ("Match summary", on("utilities.matchSummary")),
            ("Report reminder", on("utilities.reportReminder")),
        ];
        let ui = &mut *ctx.ui;
        let inr = system_card(ui, place(3), Icon::Utilities, "UTILITIES");
        let mut ry = inr.y;
        ry = status_row(
            ui,
            inr.x,
            ry,
            inr.w,
            if !rs.hosted {
                State::Info
            } else if rs.chat_reader {
                State::Ok
            } else {
                State::Warn
            },
            "Chat reader",
            &if !rs.hosted {
                "preview".to_string()
            } else if rs.chat_reader {
                format!("{} lines read", rs.chat_lines)
            } else {
                "unavailable".into()
            },
        );
        // (What this version of the game does not have is not in the list: Fast Buy.)
        for (name, on) in list.into_iter().filter_map(|(name, on)| Some((name, on?))) {
            ry = status_row(
                ui,
                inr.x,
                ry,
                inr.w,
                if on { State::Ok } else { State::Off },
                name,
                if on { "on" } else { "off" },
            );
        }
        if live.bedwars_pregame {
            status_row(
                ui,
                inr.x,
                ry,
                inr.w,
                State::Info,
                "Bed Wars lobby",
                if live.mode.is_empty() { "mode unknown" } else { &live.mode },
            );
        }
    }
    {
        let st = host::identity_stats(ctx.host);
        let nicked = host::identity_nicked(ctx.host).len();
        let b = |k: &str| ctx.settings.find(k).is_some_and(|s| s.b());
        let skin = b("identity.skinDenick");
        let auto = b("identity.autoLookup");
        let nd = b("identity.numberDenick");
        let key = ctx.settings.find("identity.bordicKey").is_some_and(|s| !s.text.is_empty());
        let ui = &mut *ctx.ui;
        let inr = system_card(ui, place(4), Icon::Globe, "IDENTITY & NETWORK");
        let mut ry = inr.y;
        ry = status_row(
            ui,
            inr.x,
            ry,
            inr.w,
            if skin { State::Ok } else { State::Off },
            "Skin denicker",
            if skin { if auto { "automatic" } else { "on request" } } else { "off" },
        );
        ry = status_row(
            ui,
            inr.x,
            ry,
            inr.w,
            if !nd {
                State::Off
            } else if key {
                State::Ok
            } else {
                State::Warn
            },
            "Number denicker",
            if !nd {
                "off"
            } else if key {
                "on"
            } else {
                "needs a key"
            },
        );
        ry = status_row(ui, inr.x, ry, inr.w, State::Info, "Nicked players seen", &nicked.to_string());
        ry = status_row(
            ui,
            inr.x,
            ry,
            inr.w,
            if st.failures != 0 { State::Warn } else { State::Info },
            "Lookups",
            &format!("{} sent \u{b7} {} failed", st.requests, st.failures),
        );
        if st.pending != 0 {
            ry = status_row(ui, inr.x, ry, inr.w, State::Info, "Queued", &st.pending.to_string());
        }
        if !st.last_error.is_empty() {
            ry = status_row(ui, inr.x, ry, inr.w, State::Warn, "Last error", &st.last_error);
        }
        ui.fonts.draw_wrapped(
            &mut ui.r,
            &ty::CAPTION,
            inr.x,
            ry + 2.0,
            inr.w,
            "No analytics or telemetry. Online only for the above and what Settings \u{203a} Updates and Discord have switched on.",
            t.text_faint,
            3.0,
            0,
        );
    }
    {
        let dir = host::data_directory(ctx.host);
        let history = ctx.settings.get_bool("data.history", false);
        let journal = ctx.settings.get_bool("data.journal", false);
        let ui = &mut *ctx.ui;
        let inr = system_card(ui, place(5), Icon::Database, "DATA");
        let mut ry = inr.y;
        ry = status_row(ui, inr.x, ry, inr.w, State::Ok, "Settings", "auto-saved");
        ry = status_row(
            ui,
            inr.x,
            ry,
            inr.w,
            if history { State::Ok } else { State::Off },
            "Player history",
            if history { "on" } else { "off" },
        );
        ry = status_row(
            ui,
            inr.x,
            ry,
            inr.w,
            if journal { State::Ok } else { State::Off },
            "Session journal",
            if journal { "on" } else { "off" },
        );
        txt(ui, ty::CAPTION, inr.x, ry + 4.0, "Location", t.text_faint);
        ui.fonts.draw_wrapped(
            &mut ui.r,
            &ty::MONO,
            inr.x,
            ry + 22.0,
            inr.w,
            if dir.is_empty() { "\u{2014}" } else { &dir },
            t.text_muted,
            2.0,
            2,
        );
        let bw = button_width(ui, "Open folder", true);
        if button(
            ui,
            hash_id("status-open-data"),
            Rect::new(inr.x, inr.b() - 34.0, bw, 32.0),
            "Open folder",
            ButtonKind::Secondary,
            Some(Icon::Folder),
        ) {
            host::open_folder(ctx.host, &dir);
        }
    }
    y += (ch + gap) * (6 / columns) as f32 + tall - ch;

    y += diagnostics_card(ctx, area.x, y, w) + gap;

    {
        let lines = host::log_recent(ctx.host, 16);
        let ui = &mut *ctx.ui;
        let lh = 54.0 + lines.len().max(1) as f32 * 19.0 + 10.0;
        let c = Rect::new(area.x, y, w, lh);
        card(ui, c, false, -1.0);
        draw_icon(&mut ui.r, Icon::Layers, c.x + 20.0, c.y + 17.0, 16.0, t.text_muted, 1.6);
        txt(ui, ty::OVERLINE, c.x + 44.0, c.y + 19.0, "RUNTIME LOG", t.text_faint);
        txta(
            ui,
            ty::CAPTION,
            c.r() - 22.0,
            c.y + 18.0,
            "newest last \u{b7} full logs in the data folder",
            t.text_faint,
            Align::Right,
            0.0,
        );
        let mut ly = c.y + 48.0;
        if lines.is_empty() {
            txt(ui, ty::SMALL, c.x + 22.0, ly, "Nothing logged yet.", t.text_faint);
        }
        for l in &lines {
            txta(ui, ty::MONO, c.x + 22.0, ly, l, t.text_muted, Align::Left, c.w - 44.0);
            ly += 19.0;
        }
        y += lh + gap;
    }
    end_scroll(ctx.ui, sid, view, y - (top + off));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::EngineInfo;

    fn hosted(state: HostState, queries: u64) -> RuntimeStatus {
        RuntimeStatus {
            hosted: true,
            engine: EngineInfo { state, queries, ..Default::default() },
            ..Default::default()
        }
    }

    /// The *Engine view* row reports the direct read path; the preview, which is not hosted, reads "in game only", so the page
    /// references do not change.
    #[test]
    fn the_engine_view_row_reports_the_direct_read_path() {
        assert_eq!(view_value(&RuntimeStatus::default()), "in game only");
        assert_eq!(view_value(&hosted(HostState::Running, 0)), "direct");
        assert_eq!(view_value(&hosted(HostState::Running, 12_345)), "direct \u{b7} 12,345 reads");
        assert_eq!(view_value(&hosted(HostState::Restarted, 7)), "direct \u{b7} 7 reads");
        assert_eq!(view_value(&hosted(HostState::Stopped, 7)), "off");
        assert_eq!(view_value(&hosted(HostState::Unavailable, 0)), "off");
        for state in [HostState::Running, HostState::Restarted, HostState::Stopped, HostState::Unavailable] {
            let v = view_value(&hosted(state, 3));
            assert!(!v.contains("update") && !v.contains("verified") && !v.contains("repaired"), "{v}");
        }
    }
}
