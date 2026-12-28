//! Settings → General → Your servers: the addresses that Vigil observes on, one to a row, and the profiles for a server with a name of its own.

use vigil_formats::servers::{self, Combat, Kind, Profile, Profiles};
use vigil_ui::cpp::{maxf, minf};
use vigil_ui::font::{Align, type_ as ty};
use vigil_ui::gfx::Rect;
use vigil_ui::icons::{Icon, draw_icon};
use vigil_ui::widgets::{
    ButtonKind, Id, Ui, button, button_width, card, chip, chip_width, hash_id, hash_id_seed, icon_button, mix_id,
    section_header, segmented, text_field, vk,
};

use crate::host;
use crate::state::{AddressField, Ctx, ServerDraft, lh, s, tw, txt, txta};

/// The settings that keep them (vigil-runtime's declarations.rs): both lists, the first for SMPs, and the profiles.
const LISTS: [&str; 2] = ["servers.smp", "servers.pvp"];
const PROFILES: &str = "servers.own";
const KINDS: [&str; 2] = ["SMP", "PvP"];
const COMBAT: [&str; 3] = ["Automatic", "1.8", "Modern"];
const REPORTS: [&str; 3] = ["Server\u{2019}s window", "With a reason", "Own command"];

/// The command that reports a player on the server where the user is.
pub fn report_here(ctx: &mut Ctx<'_>) -> String {
    let server = host::runtime_status(ctx.host).server;
    let address = server.split(" \u{b7} ").next().unwrap_or_default();
    let own = ctx.settings.find(PROFILES).map(|s| servers::from_text(s.text.as_bytes())).unwrap_or_default();
    let all = Profiles::new(&own, b"", b"");
    servers::report_of(all.of(address.as_bytes())).to_string()
}

const ROW: f32 = 42.0;

fn draft_of(p: &Profile, number: u64) -> ServerDraft {
    ServerDraft {
        name: p.name.clone(),
        kind: i32::from(p.kind != Kind::Smp),
        combat: match p.combat {
            Combat::Automatic => 0,
            Combat::OneEight => 1,
            Combat::Modern => 2,
        },
        addresses: p.addresses.clone(),
        reports: match p.report.as_str() {
            "" | servers::REPORT => 0,
            servers::REPORT_WITH_REASON => 1,
            _ => 2,
        },
        report: p.report.clone(),
        number,
        ..ServerDraft::default()
    }
}

/// The profiles as Vigil uses and keeps them. (One without an address stays: somebody is still at it.)
fn profiles_of(drafts: &[ServerDraft]) -> Vec<Profile> {
    let mut own: Vec<Profile> = Vec::new();
    for d in drafts {
        let name = d.name.trim().to_string();
        if name.is_empty() || own.iter().any(|p| p.name == name) {
            continue;
        }
        own.push(Profile {
            name,
            kind: if d.kind == 0 { Kind::Smp } else { Kind::Pvp },
            combat: [Combat::Automatic, Combat::OneEight, Combat::Modern][d.combat.clamp(0, 2) as usize],
            addresses: d.addresses.clone(),
            report: match d.reports {
                1 => servers::REPORT_WITH_REASON.to_string(),
                2 => servers::report_command(&d.report),
                _ => String::new(),
            },
        });
    }
    own
}

/// What a profile still needs before Vigil can use it, or uses only a part of.
fn needs(drafts: &[ServerDraft], i: usize) -> Option<String> {
    let name = drafts[i].name.trim();
    if name.is_empty() {
        return Some("Give it a name: without one it is not kept.".into());
    }
    if drafts[..i].iter().any(|d| d.name.trim() == name) {
        return Some("Another one has this name already.".into());
    }
    if drafts[i].addresses.is_empty() {
        return Some("Add its address, for example play.example.net.".into());
    }
    drafts[i].addresses.iter().find_map(|a| {
        let first = drafts[..i].iter().find(|d| d.addresses.iter().any(|b| servers::is_of(a, b)))?;
        Some(format!("{a} belongs to \u{201c}{}\u{201d} already, which stands above.", first.name.trim()))
    })
}

/// Takes what somebody typed or pasted into `list`: one address, or several.
fn take(field: &mut AddressField, has: impl Fn(&str) -> bool, list: &mut Vec<String>) -> bool {
    let typed = servers::addresses(field.text.as_bytes());
    let new: Vec<String> = typed.iter().filter(|a| !has(a.as_str()) && !list.contains(a)).cloned().collect();
    field.refused = match (typed.is_empty(), new.is_empty()) {
        (true, _) => "That is no address. One looks like play.example.net or 10.0.0.7.".into(),
        (_, true) => format!("{} is in a list already.", typed[0]),
        _ => String::new(),
    };
    if new.is_empty() {
        return false;
    }
    list.extend(new);
    field.text.clear();
    true
}

/// A field for an address with its button; whether the user wants it taken. Enter takes it too, and the field stays ready for the next.
fn address_field(ui: &mut Ui, id: Id, rc: Rect, field: &mut AddressField) -> bool {
    let label = "Add";
    let bw = button_width(ui, label, true);
    let entered = ui.focus == id && ui.input.keys.iter().any(|k| k.down && k.vk == vk::RETURN);
    let at = Rect::new(rc.x, rc.y, rc.w - bw - 8.0, rc.h);
    if text_field(ui, id, at, &mut field.text, "play.example.net", Icon::Globe, false, 1000) {
        field.refused.clear();
    }
    let at = Rect::new(rc.r() - bw, rc.y, bw, rc.h);
    let pressed = button(ui, mix_id(id, 20), at, label, ButtonKind::Secondary, Some(Icon::Plus));
    if entered || pressed {
        (ui.focus, ui.kb_focus) = (id, id);
    }
    // (Nothing typed: the button only leads to the field.)
    (entered || pressed) && !field.text.trim().is_empty()
}

fn notice(ui: &mut Ui, x: f32, y: f32, w: f32, text: &str) {
    let t = ui.th();
    let tone = if t.light { t.sev_notice.darker(0.2) } else { t.sev_notice };
    draw_icon(&mut ui.r, Icon::Warning, x, y + 1.0, 14.0, t.sev_notice, 1.5);
    txta(ui, ty::SMALL, x + 20.0, y, text, tone, Align::Left, w - 20.0);
}

/// The sign of the server that the user is on.
fn here(ui: &mut Ui, x: f32, y: f32) {
    let (c, w) = (ui.th().sev_clear, chip_width(ui, "You are here"));
    chip(ui, Rect::new(x, y, w, 20.0), "You are here", c, false);
}

/// Returns the height it took.
pub fn draw(ctx: &mut Ctx<'_>, x: f32, y: f32, w: f32) -> f32 {
    if ctx.settings.find(PROFILES).is_none() {
        return 0.0;
    }
    if ctx.ui.flash_key.starts_with("servers.") {
        ctx.ui.flash_y = y;
    }
    let server = host::runtime_status(ctx.host).server;
    let server = server.split(" \u{b7} ").next().and_then(|a| servers::host_of(a.as_bytes())).unwrap_or_default();
    let h = addresses(ctx, &server, x, y, w);
    h + profiles(ctx, &server, x, y + h, w)
}

/// Every address of both lists: which list, and its place there.
fn listed(ctx: &Ctx<'_>) -> [Vec<String>; 2] {
    LISTS.map(|key| ctx.settings.find(key).map(|s| servers::addresses(s.text.as_bytes())).unwrap_or_default())
}

fn keep(ctx: &mut Ctx<'_>, lists: &[Vec<String>; 2]) {
    for (key, list) in LISTS.iter().zip(lists) {
        if let Some(i) = ctx.settings.index_of(key) {
            let text = list.join(", ");
            if ctx.settings.get(i).text != text {
                ctx.settings.set_text(ctx.host, i, &text);
            }
        }
    }
}

fn addresses(ctx: &mut Ctx<'_>, server: &str, x: f32, y: f32, w: f32) -> f32 {
    let t = ctx.ui.th();
    let mut lists = listed(ctx);
    let before = lists.clone();
    let count: usize = lists.iter().map(Vec::len).sum();
    let mut field = std::mem::take(&mut ctx.state.new_server);
    let own = ctx.settings.find(PROFILES).map(|s| servers::from_text(s.text.as_bytes())).unwrap_or_default();
    let is_new = !server.is_empty()
        && Profiles::new(&own, lists[0].join(",").as_bytes(), lists[1].join(",").as_bytes())
            .of(server.as_bytes())
            .is_none();

    let (left, inner) = (x + 22.0, w - 44.0);
    let about = "Vigil observes on these whatever \u{201c}Run outside Hypixel\u{201d} says: on an SMP as soon as you join, on a PvP server \
                 from the first hit on. example.net also stands for play.example.net.";
    let ui = &mut *ctx.ui;
    let about_h = ui.fonts.wrap(&ty::SMALL, about, inner).len() as f32 * (lh(ui, ty::SMALL) + 2.0);
    let refused_h = if field.refused.is_empty() { 0.0 } else { 24.0 };
    let top = 44.0 + about_h + 12.0;
    let new_h = if is_new { ROW + 8.0 } else { 0.0 };
    let c = Rect::new(x, y, w, top + new_h + maxf(count as f32, 1.0) * ROW + 10.0 + 32.0 + refused_h + 20.0);
    card(ui, c, false, -1.0);
    let title = if count == 0 { String::new() } else { format!("{count} in the list") };
    section_header(ui, left, y + 18.0, "YOUR SERVERS", &title);
    ui.fonts.draw_wrapped(&mut ui.r, &ty::SMALL, left, y + 42.0, inner, about, t.text_muted, 2.0, 0);
    let mut yy = y + top;

    let kinds = KINDS.map(String::from);
    let kinds_w = 116.0;
    if is_new {
        let rc = Rect::new(left, yy, inner, ROW);
        ui.r.round_rect(rc, t.radius_control + 2.0, t.accent_soft());
        draw_icon(&mut ui.r, Icon::Globe, rc.x + 12.0, rc.cy() - 8.0, 16.0, t.accent, 1.6);
        let mut right = rc.r() - 6.0;
        for (kind, label) in ["Add as SMP", "Add as PvP"].into_iter().enumerate().rev() {
            let bw = button_width(ui, label, false);
            right -= bw;
            let at = Rect::new(right, rc.y + 6.0, bw, 30.0);
            if button(ui, hash_id(label), at, label, ButtonKind::Secondary, None) {
                lists[kind].push(server.to_string());
            }
            right -= 8.0;
        }
        let l = lh(ui, ty::BODY);
        let words = format!("You are on {server}.");
        txta(ui, ty::BODY, rc.x + 38.0, rc.cy() - l * 0.5, &words, t.text, Align::Left, right - rc.x - 44.0);
        yy += new_h;
    }
    if count == 0 {
        let l = lh(ui, ty::BODY);
        txt(ui, ty::BODY, left, yy + (ROW - l) * 0.5, "No server yet. Add the first one below.", t.text_faint);
        yy += ROW;
    }
    let (mut moved, mut gone, mut profile) = (None, None, None);
    for (kind, list) in before.iter().enumerate() {
        for (i, address) in list.iter().enumerate() {
            let rc = Rect::new(left, yy, inner, ROW);
            let id = |part: &str| mix_id(hash_id(part), hash_id(address));
            if ui.hover(&rc) {
                ui.r.round_rect(rc.inset2(-8.0, 1.0), t.radius_control + 2.0, t.surface_hover.alpha(0.55));
            }
            draw_icon(&mut ui.r, Icon::Globe, rc.x + 2.0, rc.cy() - 8.0, 16.0, t.text_faint, 1.5);
            let bin = Rect::new(rc.r() - 30.0, rc.y + 6.0, 30.0, 30.0);
            if icon_button(ui, id("address-remove"), bin, Icon::Trash, "Remove it from the list", false) {
                gone = Some((kind, i));
            }
            let edit = bin.offset(-32.0, 0.0);
            let tip = "Make a profile of it: a name, more addresses, how people fight there";
            if icon_button(ui, id("address-profile"), edit, Icon::Edit, tip, false) {
                profile = Some((kind, i));
            }
            let at = Rect::new(edit.x - 8.0 - kinds_w, rc.y + 7.0, kinds_w, 28.0);
            let mut chosen = kind as i32;
            if segmented(ui, id("address-kind"), at, &kinds, &mut chosen) {
                moved = Some((kind, i));
            }
            let mut room = at.x - rc.x - 38.0;
            let name_w = minf(tw(ui, ty::BODY_STRONG, address), room);
            if !server.is_empty() && servers::is_of(server, address) {
                let need = chip_width(ui, "You are here") + 10.0;
                if room - name_w >= need {
                    here(ui, rc.x + 28.0 + name_w + 10.0, rc.cy() - 10.0);
                    room -= need;
                }
            }
            let l = lh(ui, ty::BODY_STRONG);
            txta(ui, ty::BODY_STRONG, rc.x + 28.0, rc.cy() - l * 0.5, address, t.text, Align::Left, room);
            yy += ROW;
        }
    }
    yy += 10.0;
    let at = Rect::new(left, yy + 1.0, kinds_w, 30.0);
    segmented(ui, hash_id("address-new-kind"), at, &kinds, &mut ctx.state.new_server_kind);
    let at = Rect::new(at.r() + 10.0, yy, inner - kinds_w - 10.0, 32.0);
    if address_field(ui, hash_id("address-new"), at, &mut field) {
        let both = lists.concat();
        let kind = ctx.state.new_server_kind.clamp(0, 1) as usize;
        take(&mut field, |a| both.iter().any(|b| b == a), &mut lists[kind]);
    }
    if !field.refused.is_empty() {
        notice(ui, left, yy + 38.0, inner, &field.refused);
    }
    ctx.state.new_server = field;

    if let Some((kind, i)) = moved {
        let address = lists[kind].remove(i);
        lists[1 - kind].push(address);
    }
    if let Some((kind, i)) = gone.or(profile) {
        let address = lists[kind].remove(i);
        if gone.is_none() {
            sync(ctx);
            let draft = ServerDraft {
                name: name_for(&address, &ctx.state.own_servers),
                kind: kind as i32,
                addresses: vec![address],
                open: true,
                number: next_number(&ctx.state.own_servers),
                ..ServerDraft::default()
            };
            ctx.ui.focus = hash_id_seed("server-name", draft.number);
            ctx.ui.kb_focus = ctx.ui.focus;
            ctx.state.own_servers.push(draft);
            keep_profiles(ctx);
        }
    }
    if lists != before {
        keep(ctx, &lists);
    }
    c.h + 14.0
}

/// A name to begin with: `play.example.net` gives Example.
fn name_for(address: &str, drafts: &[ServerDraft]) -> String {
    let parts: Vec<&str> = address.split('.').collect();
    let is_number = address.contains(':') || address.chars().all(|c| c.is_ascii_digit() || c == '.');
    let part = if is_number || parts.len() < 2 { address } else { parts[parts.len() - 2] };
    let mut letters = part.chars();
    let name: String = letters.next().map(|c| c.to_uppercase().chain(letters).take(36).collect()).unwrap_or_default();
    let taken = |n: &str| drafts.iter().any(|d| d.name.trim() == n);
    if !taken(&name) {
        return name;
    }
    (2..).map(|i| format!("{name} {i}")).find(|n| !taken(n)).unwrap_or(name)
}

fn next_number(drafts: &[ServerDraft]) -> u64 {
    drafts.iter().map(|d| d.number + 1).max().unwrap_or(0)
}

/// The drafts are those of the setting, unless it is they that wrote it.
fn sync(ctx: &mut Ctx<'_>) {
    let kept = ctx.settings.find(PROFILES).map(|st| st.text.clone()).unwrap_or_default();
    if ctx.state.own_servers_text != kept {
        let own = servers::from_text(kept.as_bytes());
        ctx.state.own_servers = own.iter().enumerate().map(|(i, p)| draft_of(p, i as u64)).collect();
        ctx.state.own_servers_text = kept;
    }
}

fn keep_profiles(ctx: &mut Ctx<'_>) {
    let text = s(&servers::to_text(&profiles_of(&ctx.state.own_servers))).into_owned();
    if let (true, Some(i)) = (text != ctx.state.own_servers_text, ctx.settings.index_of(PROFILES)) {
        ctx.settings.set_text(ctx.host, i, &text);
        ctx.state.own_servers_text = text;
    }
}

const CLOSED: f32 = 58.0;
const LINE: f32 = 32.0;

/// A profile's height in the list.
fn height(d: &ServerDraft, missing: bool, has_combat: bool) -> f32 {
    let notice = if missing { 28.0 } else { 0.0 };
    if !d.open {
        return CLOSED + notice;
    }
    let combat = if has_combat { 40.0 } else { 0.0 };
    let refused = if d.new_address.refused.is_empty() { 0.0 } else { 24.0 };
    let report = if d.reports == 2 { 84.0 } else { 44.0 } + 22.0;
    CLOSED + 44.0 + combat + report + 24.0 + d.addresses.len() as f32 * LINE + 38.0 + refused + notice + 12.0
}

/// The profiles: a name, an SMP or a server for PvP, how people fight there, and the addresses. Closed, each says it in two lines.
fn profiles(ctx: &mut Ctx<'_>, server: &str, x: f32, y: f32, w: f32) -> f32 {
    sync(ctx);
    let t = ctx.ui.th();
    // (1.8.9 has only its own way to fight.)
    let has_combat = ctx.settings.find("combat.rules").is_some();
    let mut drafts = std::mem::take(&mut ctx.state.own_servers);
    let missing: Vec<_> = (0..drafts.len()).map(|i| needs(&drafts, i)).collect();
    let heights: Vec<f32> = drafts.iter().zip(&missing).map(|(d, m)| height(d, m.is_some(), has_combat)).collect();
    let (left, inner) = (x + 22.0, w - 44.0);
    let ui = &mut *ctx.ui;
    let about = "For a server that needs more than a list says: a name for Status, several addresses, how people fight there, or how to report a player. Profiles \
                 come before the list above, the upper one first.";
    let about_h = ui.fonts.wrap(&ty::SMALL, about, inner).len() as f32 * (lh(ui, ty::SMALL) + 2.0);
    let top = 44.0 + about_h + 12.0;
    let gaps = drafts.len() as f32 * 8.0;
    let c = Rect::new(x, y, w, top + heights.iter().sum::<f32>() + gaps + 32.0 + 20.0);
    card(ui, c, false, -1.0);
    section_header(ui, left, y + 18.0, "SERVER PROFILES", "");
    ui.fonts.draw_wrapped(&mut ui.r, &ty::SMALL, left, y + 42.0, inner, about, t.text_muted, 2.0, 0);
    // The one that counts where the user is now.
    let own = profiles_of(&drafts);
    let current = Profiles::new(&own, b"", b"").of(server.as_bytes()).map(|p| p.name.clone());
    let current = current.filter(|name| own.iter().any(|p| p.name == *name));

    let mut yy = y + top;
    let count = drafts.len();
    let (mut edited, mut gone, mut up) = (false, None, None);
    for (i, d) in drafts.iter_mut().enumerate() {
        let id = |part: &str| hash_id_seed(part, d.number);
        let rc = Rect::new(left, yy, inner, heights[i]);
        ui.r.round_rect(rc, t.radius_control + 2.0, t.inset);
        ui.r.round_rect_stroke(rc, t.radius_control + 2.0, 1.0, if d.open { t.border_strong } else { t.border });
        let (il, iw) = (rc.x + 14.0, rc.w - 28.0);

        // The line that is always there; a press on it opens and closes.
        let armed = ui.time - f64::from(*ui.value(id("server-armed"), -100.0)) < 3.0;
        let bin = Rect::new(rc.r() - 40.0, yy + 14.0, 30.0, 30.0);
        let tip = if armed { "Press again to remove it" } else { "Remove this profile" };
        if icon_button(ui, id("server-remove"), bin, if armed { Icon::Check } else { Icon::Trash }, tip, armed) {
            let empty = d.name.trim().is_empty() && d.addresses.is_empty();
            if armed || empty {
                gone = Some(i);
            } else {
                let now = ui.time as f32;
                *ui.value(id("server-armed"), -100.0) = now;
            }
        }
        let mut buttons = bin.x;
        if i > 0 {
            buttons -= 32.0;
            let at = Rect::new(buttons, yy + 14.0, 30.0, 30.0);
            if icon_button(ui, id("server-up"), at, Icon::ChevronUp, "Move it up: it is asked earlier", false) {
                up = Some(i);
            }
        }
        let head = Rect::new(rc.x, yy, buttons - rc.x - 4.0, CLOSED);
        let (clicked, hover, _) = ui.pressable(id("server-open"), &head);
        if clicked {
            d.open = !d.open;
        }
        let tone = if hover { t.text } else { t.text_muted };
        let sign = if d.open { Icon::ChevronDown } else { Icon::ChevronRight };
        draw_icon(&mut ui.r, sign, il - 2.0, yy + CLOSED * 0.5 - 8.0, 16.0, tone, 1.6);
        let name = if d.name.trim().is_empty() { "New profile" } else { d.name.trim() };
        let (words_x, mut room) = (il + 24.0, buttons - il - 34.0);
        if current.as_deref() == Some(name) {
            let need = chip_width(ui, "You are here") + 10.0;
            let name_w = minf(tw(ui, ty::BODY_STRONG, name), room);
            if room - name_w >= need {
                here(ui, words_x + name_w + 10.0, yy + 9.0);
                room -= need;
            }
        }
        txta(ui, ty::BODY_STRONG, words_x, yy + 10.0, name, t.text, Align::Left, room);
        let mut words = KINDS[d.kind.clamp(0, 1) as usize].to_string();
        if has_combat && d.combat > 0 {
            words += &format!(" \u{b7} {} combat", COMBAT[d.combat.clamp(0, 2) as usize]);
        }
        words += &match d.addresses.as_slice() {
            [] => " \u{b7} no address".to_string(),
            [one] => format!(" \u{b7} {one}"),
            [one, rest @ ..] => format!(" \u{b7} {one} and {} more", rest.len()),
        };
        txta(ui, ty::SMALL, words_x, yy + 31.0, &words, t.text_muted, Align::Left, buttons - words_x - 10.0);
        let mut at_y = yy + CLOSED;

        // (`height` was asked before this frame's press.)
        if heights[i] > CLOSED + 30.0 {
            let kinds_w = 116.0;
            let field = Rect::new(il, at_y, iw - kinds_w - 10.0, 32.0);
            edited |= text_field(
                ui,
                id("server-name"),
                field,
                &mut d.name,
                "Name, for example My SMP",
                Icon::Edit,
                false,
                40,
            );
            let at = Rect::new(rc.r() - 14.0 - kinds_w, at_y + 1.0, kinds_w, 30.0);
            edited |= segmented(ui, id("server-kind"), at, &KINDS.map(String::from), &mut d.kind);
            at_y += 44.0;
            if has_combat {
                txt(ui, ty::SMALL, il, at_y + 7.0, "How people fight there", t.text_muted);
                let ways_w = minf(250.0, iw * 0.6);
                let at = Rect::new(rc.r() - 14.0 - ways_w, at_y, ways_w, 30.0);
                edited |= segmented(ui, id("server-combat"), at, &COMBAT.map(String::from), &mut d.combat);
                at_y += 40.0;
            }
            txt(ui, ty::SMALL, il, at_y + 7.0, "Reporting a player", t.text_muted);
            let ways_w = minf(350.0, iw * 0.68);
            let at = Rect::new(rc.r() - 14.0 - ways_w, at_y, ways_w, 30.0);
            edited |= segmented(ui, id("server-reports"), at, &REPORTS.map(String::from), &mut d.reports);
            at_y += 40.0;
            // (`height` was asked before a press on "Own command".)
            if d.reports == 2
                && heights[i] > height(&ServerDraft { reports: 0, ..d.clone() }, missing[i].is_some(), has_combat)
            {
                let at = Rect::new(il, at_y, iw, 32.0);
                let hint = "/report <player> <reason>";
                edited |= text_field(ui, id("server-report"), at, &mut d.report, hint, Icon::Report, false, 90);
                at_y += 40.0;
            }
            let own = servers::report_command(&d.report);
            let sends = match d.reports {
                1 => servers::REPORT_WITH_REASON,
                2 if own.is_empty() => servers::REPORT,
                2 => &own,
                _ => servers::REPORT,
            };
            let sent = String::from_utf8_lossy(&servers::report_line(sends, b"Steve", b"KillAura")).into_owned();
            let then = if sends.contains(servers::REASON) {
                "Vigil asks for the reason"
            } else {
                "the server asks for the rest, if it wants more"
            };
            let words = format!("Sends {sent}: {then}.");
            txta(ui, ty::CAPTION, il, at_y, &words, t.text_faint, Align::Left, iw);
            at_y += 26.0;
            txt(ui, ty::CAPTION, il, at_y + 4.0, "ADDRESSES", t.text_faint);
            at_y += 24.0;
            let mut without = None;
            for (k, address) in d.addresses.iter().enumerate() {
                let line = Rect::new(il, at_y, iw, LINE);
                let l = lh(ui, ty::BODY);
                draw_icon(&mut ui.r, Icon::Globe, il, line.cy() - 7.0, 14.0, t.text_faint, 1.5);
                txta(ui, ty::BODY, il + 24.0, line.cy() - l * 0.5, address, t.text, Align::Left, iw - 64.0);
                let at = Rect::new(line.r() - 28.0, line.y + 2.0, 28.0, 28.0);
                let part = mix_id(id("server-address"), hash_id(address));
                if icon_button(ui, part, at, Icon::Close, "Remove this address", false) {
                    without = Some(k);
                }
                at_y += LINE;
            }
            let at = Rect::new(il, at_y + 4.0, iw, 32.0);
            if address_field(ui, id("server-new-address"), at, &mut d.new_address) {
                edited |= take(&mut d.new_address, |_| false, &mut d.addresses);
            }
            at_y += 38.0;
            if !d.new_address.refused.is_empty() && at_y + 24.0 <= rc.b() {
                notice(ui, il, at_y + 4.0, iw, &d.new_address.refused);
                at_y += 24.0;
            }
            if let Some(k) = without {
                d.addresses.remove(k);
                edited = true;
            }
        }
        if let Some(what) = &missing[i] {
            notice(ui, il, minf(at_y + 2.0, rc.b() - 26.0), iw, what);
        }
        yy += heights[i] + 8.0;
    }
    if let Some(i) = gone {
        drafts.remove(i);
        (ui.focus, ui.kb_focus) = (0, 0);
        edited = true;
    } else if let Some(i) = up.filter(|i| *i < count) {
        drafts.swap(i - 1, i);
        edited = true;
    }
    let label = "Add a server profile";
    let bw = button_width(ui, label, true);
    let add = Rect::new(left, yy, bw, 32.0);
    if button(ui, hash_id("server-add"), add, label, ButtonKind::Secondary, Some(Icon::Plus)) {
        let number = next_number(&drafts);
        drafts.push(ServerDraft { number, open: true, ..ServerDraft::default() });
        ui.focus = hash_id_seed("server-name", number);
        ui.kb_focus = ui.focus;
    }
    ctx.state.own_servers = drafts;
    if edited {
        keep_profiles(ctx);
    }
    c.h + 14.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(name: &str, addresses: &[&str]) -> ServerDraft {
        ServerDraft {
            name: name.into(),
            addresses: addresses.iter().map(|a| a.to_string()).collect(),
            ..ServerDraft::default()
        }
    }

    #[test]
    fn what_is_typed_comes_into_the_list_once() {
        let mut list = vec!["a.net".to_string()];
        let typed = |text: &str, list: &mut Vec<String>| {
            let mut f = AddressField { text: text.into(), refused: String::new() };
            let taken = take(&mut f, |a| a == "other.net", list);
            (taken, f.text, f.refused)
        };
        assert_eq!(typed(" Play.B.net:25565 ", &mut list), (true, String::new(), String::new()));
        assert_eq!(typed("c.net, a.net d.net", &mut list), (true, String::new(), String::new()));
        assert_eq!(list, ["a.net", "play.b.net", "c.net", "d.net"]);
        for (text, why) in [("http://x/y", "no address"), ("a.net", "already"), ("other.net", "already")] {
            let (taken, left, refused) = typed(text, &mut list);
            assert!(!taken && left == text && refused.contains(why), "{refused}");
        }
        assert_eq!(list.len(), 4);
    }

    #[test]
    fn a_profile_says_what_it_lacks() {
        let all = [
            draft("Friends", &["a.net"]),
            draft(" ", &["b.net"]),
            draft("Friends", &["c.net"]),
            draft("Arena", &[]),
            draft("Eu", &["eu.a.net"]),
            draft("Good", &["g.net"]),
        ];
        let said: Vec<Option<String>> = (0..all.len()).map(|i| needs(&all, i)).collect();
        for (i, part) in [(1, "a name"), (2, "this name"), (3, "its address"), (4, "Friends")] {
            assert!(said[i].as_deref().is_some_and(|w| w.contains(part)), "{i}: {:?}", said[i]);
        }
        assert!(said[0].is_none() && said[5].is_none());
        let kept: Vec<String> = profiles_of(&all).into_iter().map(|p| p.name).collect();
        assert_eq!(kept, ["Friends", "Arena", "Eu", "Good"]);
    }

    #[test]
    fn a_new_profile_has_a_name_to_begin_with() {
        let taken = [draft("Example", &[])];
        assert_eq!(name_for("play.example.net", &[]), "Example");
        assert_eq!(name_for("play.example.net", &taken), "Example 2");
        assert_eq!(
            (name_for("10.0.0.7", &[]).as_str(), name_for("localhost", &[]).as_str()),
            ("10.0.0.7", "Localhost")
        );
    }
}
