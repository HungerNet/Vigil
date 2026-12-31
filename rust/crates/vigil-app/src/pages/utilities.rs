//! The helpers around a match (Auto GLHF, Auto GG, the summary, the report reminder), those for Bed Wars (Auto Who, Fast Buy, Party Detector,
//! Party Queue Detector) and the identity tools. Each card says what the tool does, whether it is doing
//! anything right now, how to toggle it from the game, and what it did recently. What works on Hypixel only
//! has a tab of its own.

use vigil_ui::anim::motion;
use vigil_ui::cpp::maxf;
use vigil_ui::font::{Align, type_ as ty};
use vigil_ui::gfx::Rect;
use vigil_ui::icons::{Icon, draw_icon};
use vigil_ui::widgets::{
    begin_scroll, card, divider, end_scroll, hash_id, hash_id_seed, key_name, keycap, keycap_width, mix_id,
    scroll_to_flash, section_header, status_dot, tabs, toggle,
};

use crate::common::{epoch_ago_label, page_header, page_purpose};
use crate::host::{self, ActivityKind, LiveState, kind_name};
use crate::pages::settings::reveal_setting;
use crate::rows::{setting_row, setting_row_height};
use crate::state::{Ctx, Page, lh, txt, txta};

struct UtilityInfo {
    kind: ActivityKind,
    icon: Icon,
    name: &'static str,
    enabled: Option<usize>,
    key: Option<usize>,
    options: Vec<Option<usize>>,
}

/// What works on every server, when a match begins or is over.
fn of_a_match(k: ActivityKind) -> bool {
    use ActivityKind::{AutoGg, AutoGlhf, MatchSummary, ReportReminder};
    matches!(k, AutoGlhf | AutoGg | MatchSummary | ReportReminder)
}

fn context_status(k: ActivityKind, on: bool, live: &LiveState) -> String {
    if !on {
        return "Off".into();
    }
    if of_a_match(k) {
        // (The end is a line in the chat. Who leaves before it gets the summary and the reminder too.)
        let deaf = live.hosted && !live.chat_reader && k == ActivityKind::AutoGg;
        return match k {
            _ if deaf => "Chat unavailable",
            ActivityKind::AutoGlhf => "Ready for the next match",
            _ => "Ready for the end of a match",
        }
        .into();
    }
    if live.hosted && !live.hypixel {
        return "Waiting for Hypixel".into();
    }
    match k {
        ActivityKind::AutoWho => {
            (if live.hosted && !live.chat_reader { "Chat unavailable" } else { "Ready for the next game" }).into()
        }
        ActivityKind::FastBuy => {
            (if live.quick_buy_open { "Quick Buy open \u{b7} active" } else { "Active in the Quick Buy shop" }).into()
        }
        ActivityKind::PartyChat => {
            if live.hosted && !live.chat_reader {
                return "Chat unavailable".into();
            }
            (if live.bedwars_pregame { "Watching this lobby" } else { "Waiting for a Bed Wars lobby" }).into()
        }
        ActivityKind::PartyQueue => {
            if !live.bedwars_pregame {
                return "Waiting for a Bed Wars queue".into();
            }
            if live.queue_max_party == 1 {
                return "Solo queue \u{b7} nothing to detect".into();
            }
            if live.queue_max_party > 1 {
                format!("Watching \u{b7} parties up to {}", live.queue_max_party)
            } else {
                "Watching \u{b7} mode unknown".into()
            }
        }
        ActivityKind::AutoGlhf | ActivityKind::AutoGg | ActivityKind::MatchSummary | ActivityKind::ReportReminder => {
            String::new()
        }
    }
}

fn kind_icon(k: ActivityKind) -> Icon {
    match k {
        ActivityKind::AutoWho => Icon::Chat,
        ActivityKind::FastBuy => Icon::Shop,
        ActivityKind::PartyChat => Icon::Party,
        ActivityKind::PartyQueue => Icon::Queue,
        ActivityKind::AutoGlhf | ActivityKind::AutoGg => Icon::Chat,
        ActivityKind::MatchSummary => Icon::Evidence,
        ActivityKind::ReportReminder => Icon::Report,
    }
}

/// Whether the card shows the settings, too: while it is off only when somebody looks for one of them.
fn is_open(ctx: &Ctx<'_>, u: &UtilityInfo) -> bool {
    let sought = |i: &usize| ctx.settings.get(*i).key == ctx.state.focus_setting;
    u.enabled.is_some_and(|i| ctx.settings.get(i).b()) || u.options.iter().flatten().any(sought)
}

/// As high as what is in it, at this width.
fn card_height(ctx: &mut Ctx<'_>, u: &UtilityInfo, w: f32) -> f32 {
    let tip = u.enabled.map(|i| ctx.settings.get(i).tooltip.clone()).unwrap_or_default();
    let options: f32 = u.options.iter().flatten().map(|&i| setting_row_height(ctx.ui, ctx.settings, i, w - 30.0)).sum();
    let ui = &mut *ctx.ui;
    let tip_h = ui.fonts.wrap(&ty::SMALL, &tip, w - 40.0).len() as f32 * (lh(ui, ty::SMALL) + 3.0);
    if !is_open(ctx, u) {
        return 74.0 + tip_h + 14.0;
    }
    74.0 + tip_h + 12.0 + if u.key.is_some() { 32.0 } else { 0.0 } + options + 48.0
}

fn utility_card(ctx: &mut Ctx<'_>, u: &UtilityInfo, rc: Rect, live: &LiveState) -> f32 {
    let t = ctx.ui.th();
    let on = u.enabled.is_some_and(|i| ctx.settings.get(i).b());
    let id = hash_id_seed(u.name, 6060);
    let ui = &mut *ctx.ui;
    let onv = ui.anim(mix_id(id, 1), if on { 1.0 } else { 0.0 }, motion::SELECT);
    card(ui, rc, false, -1.0);
    if onv > 0.01 {
        ui.r.round_rect_stroke(rc, t.radius_card, 1.0, t.accent.with_alpha(0.35 * onv));
    }
    let ic = Rect::new(rc.x + 20.0, rc.y + 20.0, 40.0, 40.0);
    ui.r.round_rect(ic, 11.0, (if on { t.accent } else { t.text_faint }).with_alpha(if t.light { 0.10 } else { 0.13 }));
    draw_icon(&mut ui.r, u.icon, ic.x + 10.0, ic.y + 10.0, 20.0, if on { t.accent } else { t.text_muted }, 1.6);
    txt(ui, ty::TITLE, ic.r() + 14.0, rc.y + 20.0, u.name, t.text);
    let status = context_status(u.kind, on, live);
    let problem = status.contains("unavailable") || status.contains("Waiting for Hypixel");
    let engaged = on && !problem && (status.starts_with("Watching") || status.contains("active"));
    let sc = if !on {
        t.text_faint
    } else if problem {
        t.sev_notice
    } else {
        t.sev_clear
    };
    status_dot(ui, ic.r() + 18.0, rc.y + 50.0, sc, engaged);
    txta(
        ui,
        ty::SMALL,
        ic.r() + 28.0,
        rc.y + 43.0,
        &status,
        if on { t.text } else { t.text_faint },
        Align::Left,
        rc.w - 160.0,
    );
    if let Some(en) = u.enabled {
        if toggle(ui, mix_id(id, 2), Rect::new(rc.r() - 60.0, rc.y + 26.0, 40.0, 22.0), on) {
            ctx.settings.set(ctx.host, en, if on { 0.0 } else { 1.0 });
            host::activity_add(
                ctx.host,
                u.kind,
                &format!("{}{}", u.name, if on { " turned off" } else { " turned on" }),
            );
        }
    }
    let ui = &mut *ctx.ui;
    let mut y = rc.y + 74.0;
    if let Some(en) = u.enabled {
        let tip = ctx.settings.get(en).tooltip.clone();
        y += ui.fonts.draw_wrapped(&mut ui.r, &ty::SMALL, rc.x + 20.0, y, rc.w - 40.0, &tip, t.text_muted, 3.0, 0)
            + 12.0;
    }
    if !is_open(ctx, u) {
        return rc.h;
    }
    let ui = &mut *ctx.ui;
    if let Some(k) = u.key {
        let code = ctx.settings.get(k).i();
        let kn = key_name(code);
        txt(ui, ty::CAPTION, rc.x + 20.0, y + 3.0, "SHORTCUT", t.text_faint);
        let kw = keycap_width(ui, &kn);
        let kr = Rect::new(rc.x + 90.0, y, kw, 22.0);
        let (clicked, kh, _) = ui.pressable(mix_id(id, 3), &kr.inset(-4.0));
        keycap(ui, kr, &kn);
        txt(
            ui,
            ty::CAPTION,
            kr.r() + 10.0,
            y + 3.0,
            if code != 0 { "toggles in game" } else { "click to assign" },
            if kh { t.text } else { t.text_faint },
        );
        if clicked {
            let key = ctx.settings.get(k).key.clone();
            reveal_setting(ctx, &key);
        }
        y += 32.0;
    }
    for &o in &u.options {
        if let Some(i) = o {
            y += setting_row(ctx.ui, ctx.settings, ctx.host, i, rc.x + 10.0, y, rc.w - 30.0).0;
        }
    }
    let recent = host::activity(ctx.host, Some(u.kind), 1);
    let ui = &mut *ctx.ui;
    divider(ui, rc.x + 20.0, rc.r() - 20.0, rc.b() - 40.0);
    let last = recent.first().map_or_else(|| "Nothing yet this session".to_string(), |r| r.text.clone());
    draw_icon(&mut ui.r, Icon::Clock, rc.x + 20.0, rc.b() - 29.0, 13.0, t.text_faint, 1.4);
    txta(
        ui,
        ty::CAPTION,
        rc.x + 40.0,
        rc.b() - 28.0,
        &last,
        if recent.is_empty() { t.text_faint } else { t.text_muted },
        Align::Left,
        rc.w - 140.0,
    );
    if let Some(r) = recent.first() {
        txta(
            ui,
            ty::CAPTION,
            rc.r() - 20.0,
            rc.b() - 28.0,
            &epoch_ago_label(r.time_ms),
            t.text_faint,
            Align::Right,
            0.0,
        );
    }
    y
}

/// One denicker's card, and beneath it what was looked up: the number denicker, for Hypixel, or the skin denicker.
fn identity_tool(ctx: &mut Ctx<'_>, hypixel: bool, live: &LiveState, x: f32, y: f32, w: f32) -> f32 {
    let t = ctx.ui.th();
    let st = host::identity_stats(ctx.host);
    let mut y = y;
    section_header(ctx.ui, x + 4.0, y, "IDENTITY TOOL", "");
    y += 24.0;
    let k = |ctx: &Ctx<'_>, key: &str| ctx.settings.index_of(key);
    let enabled = k(ctx, if hypixel { "identity.numberDenick" } else { "identity.skinDenick" });
    let on = enabled.is_some_and(|i| ctx.settings.get(i).b());
    let (name, icon, options, status, problem);
    if hypixel {
        let bordic = k(ctx, "identity.bordicKey");
        let has_key = bordic.is_some_and(|i| !ctx.settings.get(i).text.is_empty());
        let away = live.hosted && !live.hypixel;
        (name, icon, options) = ("Number denicker", Icon::Identity, vec![bordic]);
        status = if !on {
            "Off".into()
        } else if !has_key {
            "Needs your Bordic API key".into()
        } else if away {
            "Waiting for Hypixel".into()
        } else {
            "Ready \u{b7} watches Bed Wars counters".to_string()
        };
        problem = on && (!has_key || away);
    } else {
        let nicked = host::identity_nicked(ctx.host).len();
        (name, icon) = ("Skin denicker", Icon::Mask);
        options = vec![k(ctx, "identity.autoLookup"), k(ctx, "identity.announce")];
        status = if !on {
            "Off".into()
        } else if nicked == 0 {
            "Ready \u{b7} no nicked players yet".into()
        } else {
            format!("{nicked} nicked this session")
        };
        problem = false;
    }
    let opt_h: f32 = options.iter().flatten().map(|&s| setting_row_height(ctx.ui, ctx.settings, s, w - 30.0)).sum();
    let tip = enabled.map(|i| ctx.settings.get(i).tooltip.clone()).unwrap_or_default();
    let ui = &mut *ctx.ui;
    let tip_h = ui.fonts.wrap(&ty::SMALL, &tip, w - 40.0).len() as f32 * (lh(ui, ty::SMALL) + 3.0);
    let rc = Rect::new(x, y, w, 74.0 + tip_h + 10.0 + opt_h + 14.0);
    let id = hash_id_seed(name, 6161);
    card(ui, rc, false, -1.0);
    if on {
        ui.r.round_rect_stroke(rc, t.radius_card, 1.0, t.accent.with_alpha(0.35));
    }
    let ic = Rect::new(rc.x + 20.0, rc.y + 20.0, 40.0, 40.0);
    ui.r.round_rect(ic, 11.0, (if on { t.accent } else { t.text_faint }).with_alpha(if t.light { 0.10 } else { 0.13 }));
    draw_icon(&mut ui.r, icon, ic.x + 10.0, ic.y + 10.0, 20.0, if on { t.accent } else { t.text_muted }, 1.6);
    txt(ui, ty::TITLE, ic.r() + 14.0, rc.y + 20.0, name, t.text);
    let dot = if !on {
        t.text_faint
    } else if problem {
        t.sev_notice
    } else {
        t.sev_clear
    };
    status_dot(ui, ic.r() + 18.0, rc.y + 50.0, dot, false);
    let c = if on { t.text } else { t.text_faint };
    txta(ui, ty::SMALL, ic.r() + 28.0, rc.y + 43.0, &status, c, Align::Left, rc.w - 160.0);
    if let Some(en) = enabled {
        if toggle(ui, mix_id(id, 2), Rect::new(rc.r() - 60.0, rc.y + 26.0, 40.0, 22.0), on) {
            ctx.settings.set(ctx.host, en, if on { 0.0 } else { 1.0 });
        }
    }
    let ui = &mut *ctx.ui;
    let mut yy = rc.y + 74.0;
    yy += ui.fonts.draw_wrapped(&mut ui.r, &ty::SMALL, rc.x + 20.0, yy, rc.w - 40.0, &tip, t.text_muted, 3.0, 0) + 10.0;
    for &s in options.iter().flatten() {
        yy += setting_row(ctx.ui, ctx.settings, ctx.host, s, rc.x + 10.0, yy, rc.w - 30.0).0;
    }
    y += rc.h + 10.0;
    let lookups = format!(
        "{}{} this session{}{}",
        st.requests,
        if st.requests == 1 { " lookup" } else { " lookups" },
        if st.failures != 0 { format!(" \u{b7} {} failed", st.failures) } else { String::new() },
        if !st.last_error.is_empty() { format!(" ({})", st.last_error) } else { String::new() }
    );
    let ui = &mut *ctx.ui;
    draw_icon(&mut ui.r, Icon::Globe, x + 6.0, y + 1.0, 13.0, t.text_faint, 1.4);
    txta(
        ui,
        ty::CAPTION,
        x + 26.0,
        y + 2.0,
        &format!(
            "{lookups} \u{b7} Mojang's public profile service and (with your key) Bordic, nothing else. Results appear in each player's Identity tab."
        ),
        t.text_faint,
        Align::Left,
        w - 30.0,
    );
    y + 30.0
}

/// The tab that has this setting.
pub fn tab_of(key: &str) -> i32 {
    let everywhere =
        matches!(key, "identity.skinDenick" | "identity.autoLookup" | "identity.announce" | "utilities.reportReminder")
            || key.starts_with("utilities.autoGg")
            || key.starts_with("utilities.autoGlhf");
    i32::from(!everywhere)
}

pub fn draw(ctx: &mut Ctx<'_>, area: Rect) {
    let top = page_header(ctx.ui, area, "Utilities", page_purpose(Page::Utilities));
    let live = host::live_state(ctx.host);
    let labels = ["Every server".to_string(), "Hypixel".to_string()];
    tabs(ctx.ui, hash_id("utility-tabs"), area.x + 6.0, top + 2.0, &labels, &mut ctx.state.utility_tab);
    divider(ctx.ui, area.x, area.r() - 8.0, top + 30.0);
    let view = Rect::new(area.x, top + 42.0, area.w, area.b() - top - 42.0);
    if ctx.state.utility_tab == 1 {
        hypixel(ctx, &live, view);
    } else {
        let sid = hash_id("utilities-everywhere-scroll");
        let y0 = view.y + begin_scroll(ctx.ui, sid, view);
        let y = around_a_match(ctx, &live, view.x, y0, view.w - 8.0);
        let y = identity_tool(ctx, false, &live, view.x, y + 6.0, view.w - 8.0) + 14.0;
        let y = activity_card(ctx, view.x, y, view.w - 8.0) + 14.0;
        scroll_to_flash(ctx.ui, sid, view, y0);
        end_scroll(ctx.ui, sid, view, y - y0);
    }
}

/// Auto GLHF and Auto GG beside each other, and beneath them the reminder.
fn around_a_match(ctx: &mut Ctx<'_>, live: &LiveState, x: f32, y: f32, w: f32) -> f32 {
    let k = |ctx: &Ctx<'_>, key: &str| ctx.settings.index_of(key);
    let glhf = UtilityInfo {
        kind: ActivityKind::AutoGlhf,
        icon: Icon::Chat,
        name: "Auto GLHF",
        enabled: k(ctx, "utilities.autoGlhf"),
        key: k(ctx, "utilities.autoGlhf.key"),
        options: vec![k(ctx, "utilities.autoGlhf.message"), k(ctx, "utilities.autoGlhf.wait")],
    };
    let gg = UtilityInfo {
        kind: ActivityKind::AutoGg,
        icon: Icon::Chat,
        name: "Auto GG",
        enabled: k(ctx, "utilities.autoGg"),
        key: k(ctx, "utilities.autoGg.key"),
        options: vec![k(ctx, "utilities.autoGg.message"), k(ctx, "utilities.autoGg.wait")],
    };
    let reminder = UtilityInfo {
        kind: ActivityKind::ReportReminder,
        icon: Icon::Report,
        name: "Report reminder",
        enabled: k(ctx, "utilities.reportReminder"),
        key: None,
        options: vec![],
    };
    let (gap, mut y) = (14.0, y);
    let half = (w - gap) * 0.5;
    let h = maxf(card_height(ctx, &glhf, half), card_height(ctx, &gg, half));
    utility_card(ctx, &glhf, Rect::new(x, y, half, h), live);
    utility_card(ctx, &gg, Rect::new(x + half + gap, y, half, h), live);
    y += h + gap;
    let h = card_height(ctx, &reminder, w);
    utility_card(ctx, &reminder, Rect::new(x, y, w, h), live);
    y + h + gap
}

/// What only Hypixel has a use for: its Bed Wars helpers and the number denicker.
fn hypixel(ctx: &mut Ctx<'_>, live: &LiveState, view: Rect) {
    let (area, top) = (view, view.y);
    let k = |ctx: &Ctx<'_>, key: &str| ctx.settings.index_of(key);
    let mut list = vec![
        UtilityInfo {
            kind: ActivityKind::AutoWho,
            icon: Icon::Chat,
            name: "Auto Who",
            enabled: k(ctx, "utilities.autoWho"),
            key: k(ctx, "utilities.autoWho.key"),
            options: vec![k(ctx, "utilities.autoWho.delay")],
        },
        UtilityInfo {
            kind: ActivityKind::FastBuy,
            icon: Icon::Shop,
            name: "Fast Buy",
            enabled: k(ctx, "utilities.fastBuy"),
            key: k(ctx, "utilities.fastBuy.key"),
            options: vec![],
        },
        UtilityInfo {
            kind: ActivityKind::PartyChat,
            icon: Icon::Party,
            name: "Party Detector",
            enabled: k(ctx, "utilities.partyChat"),
            key: k(ctx, "utilities.partyChat.key"),
            options: vec![],
        },
        UtilityInfo {
            kind: ActivityKind::PartyQueue,
            icon: Icon::Queue,
            name: "Party Queue Detector",
            enabled: k(ctx, "utilities.partyQueue"),
            key: k(ctx, "utilities.partyQueue.key"),
            options: vec![],
        },
    ];
    list.retain(|u| u.enabled.is_some()); // Fast Buy is there in 1.8.9 only.
    let sid = hash_id("utilities-scroll");
    let off = begin_scroll(ctx.ui, sid, view);
    let mut y = top + off;
    let gap = 14.0f32;
    let cw = (area.w - 8.0 - gap) * 0.5;
    // The cards are equally high: with the option whose description takes the most lines.
    let mut ch = 262.0f32;
    for i in list.iter().flat_map(|u| u.options.iter().flatten()) {
        ch = maxf(ch, 208.0 + setting_row_height(ctx.ui, ctx.settings, *i, cw - 30.0));
    }
    for (i, u) in list.iter().enumerate() {
        let rc = Rect::new(area.x + (cw + gap) * (i % 2) as f32, y + (ch + gap) * (i / 2) as f32, cw, ch);
        utility_card(ctx, u, rc, live);
    }
    y += (ch + gap) * list.len().div_ceil(2) as f32;

    y = identity_tool(ctx, true, live, area.x, y + 6.0, area.w - 8.0) + gap;

    if let Some(a) = k(ctx, "utilities.announce") {
        let row_h = setting_row_height(ctx.ui, ctx.settings, a, area.w - 42.0);
        let c = Rect::new(area.x, y, area.w - 8.0, 52.0 + row_h);
        card(ctx.ui, c, false, -1.0);
        section_header(ctx.ui, c.x + 22.0, c.y + 18.0, "OUTPUT", "");
        setting_row(ctx.ui, ctx.settings, ctx.host, a, c.x + 12.0, c.y + 44.0, c.w - 34.0);
        y += c.h + gap;
    }
    y = activity_card(ctx, area.x, y, area.w - 8.0) + gap;
    scroll_to_flash(ctx.ui, sid, view, top + off);
    end_scroll(ctx.ui, sid, view, y - (top + off));
}

/// What the utilities did, on either tab. Returns where the card ends.
fn activity_card(ctx: &mut Ctx<'_>, x: f32, y: f32, w: f32) -> f32 {
    let t = ctx.ui.th();
    // The card shows at most 12, the newest first, so no more are carried across the host bridge every frame.
    let log = host::activity(ctx.host, None, 12);
    let log_h = 52.0 + log.len().clamp(1, 12) as f32 * 34.0 + 8.0;
    let lc = Rect::new(x, y, w, log_h);
    let ui = &mut *ctx.ui;
    card(ui, lc, false, -1.0);
    section_header(ui, lc.x + 22.0, lc.y + 18.0, "ACTIVITY", "this session");
    let mut ly = lc.y + 46.0;
    if log.is_empty() {
        txt(
            ui,
            ty::SMALL,
            lc.x + 22.0,
            ly + 4.0,
            "Utilities record what they do here: matches summed up, parties found, /who sent, purchases made.",
            t.text_faint,
        );
    }
    for e in log.iter().take(12) {
        let c = if e.highlight { t.accent } else { t.text_muted };
        draw_icon(&mut ui.r, kind_icon(e.kind), lc.x + 22.0, ly + 1.0, 15.0, c, 1.6);
        txt(ui, ty::SMALL_STRONG, lc.x + 46.0, ly, kind_name(e.kind), t.text);
        txta(
            ui,
            ty::SMALL,
            lc.x + 200.0,
            ly,
            &e.text,
            if e.highlight { t.text } else { t.text_muted },
            Align::Left,
            lc.w - 300.0,
        );
        txta(ui, ty::CAPTION, lc.r() - 22.0, ly + 1.0, &epoch_ago_label(e.time_ms), t.text_faint, Align::Right, 0.0);
        ly += 34.0;
    }
    lc.b()
}
