//! Every replay that is kept: the list on the left, the chosen one on the right. Those of now are in the engine's memory; a flagged player's
//! profile that a match kept, and a saved one, bring theirs along.

use vigil_detection::evidence::{Evidence, Text};
use vigil_detection::session::PlayerRecord;
use vigil_ui::cpp::{clampf, maxf, minf};
use vigil_ui::font::{Align, type_ as ty};
use vigil_ui::gfx::{Color, Rect};
use vigil_ui::icons::{Icon, draw_icon};
use vigil_ui::sound::Sound;
use vigil_ui::widgets::{
    ButtonKind, Ui, begin_scroll, button, button_width, card, empty_state, end_scroll, format_clock, hash_bytes,
    hash_id, hash_id_seed, icon_button, segmented, text_field, vk,
};

use crate::common::{ago_label, epoch_ago_label, page_header, page_purpose, player_avatar};
use crate::evidence_card::date_text;
use crate::host::{FilmInfo, FilmsInfo};
use crate::matches::mode_name;
use crate::pages::matches::{ROW, arrows, figures, row_ground};
use crate::pages::replay;
use crate::pages::settings::section_by_name;
use crate::records::OF_A_MATCH;
use crate::state::{Ctx, Page, ProfileTab, play, s, txta};

/// A profile on the disk that may have replays.
struct Kept {
    /// As [`crate::records::RecordsService::take_loaded`] knows it.
    id: String,
    name: Text,
    about: String,
    epoch_ms: f64,
}

/// The replays of a player, the newest first: each clip with the last evidence that it shows.
fn clips(p: &PlayerRecord) -> Vec<&Evidence> {
    let last = |c: &vigil_formats::clip::Clip| {
        p.evidence
            .iter()
            .rev()
            .find(|e| c.index_of(e.tick).is_some() && p.clip_at(e.tick).is_some_and(|k| k.tick == c.tick))
    };
    let mut all: Vec<&Evidence> = p.clips.iter().filter_map(last).collect();
    all.sort_by_key(|e| std::cmp::Reverse(e.tick));
    all
}

/// The profiles of past matches and the saved ones, the newest first.
fn kept(ctx: &Ctx<'_>) -> Vec<Kept> {
    let mut all: Vec<Kept> = Vec::new();
    for m in ctx.records.matches.list() {
        for p in m.flagged.iter().filter(|p| !p.file.is_empty()) {
            let about = format!("{} \u{b7} {}", p.check, crate::matches::mode_name(&m.mode));
            let epoch_ms = m.when + m.length_ms;
            all.push(Kept { id: format!("{OF_A_MATCH}{}", p.file), name: p.name.clone(), about, epoch_ms });
        }
    }
    for p in ctx.records.store().list() {
        let about = "Saved profile".to_string();
        all.push(Kept { id: p.id.clone(), name: p.name.clone(), about, epoch_ms: p.saved_at_epoch_ms });
    }
    all.sort_by(|a, b| b.epoch_ms.total_cmp(&a.epoch_ms));
    all
}

/// The profile that the replay on the page is from, at its evidence.
fn to_profile(ctx: &mut Ctx<'_>, p: &PlayerRecord, evidence: u64) {
    let file = ctx.state.replays_file.clone();
    if ctx.state.replays_tab == 0 {
        ctx.open_player(&p.key, ProfileTab::Evidence);
    } else if let Some(name) = file.strip_prefix(OF_A_MATCH) {
        let of = |m: &&crate::matches::PastMatch| m.flagged.iter().any(|p| p.file == name);
        let when = ctx.records.matches.list().iter().find(of).map_or(0.0, |m| m.when);
        ctx.navigate(Page::Matches);
        (ctx.state.matches_tab, ctx.state.selected_match) = (0, when);
        ctx.state.matches_search.clear();
        ctx.state.match_profile = name.to_string();
    } else {
        ctx.open_record(file.as_bytes(), 3);
    }
    ctx.state.show_evidence(evidence);
}

/// Two lines of a row, with the time at the right.
fn lines(ctx: &mut Ctx<'_>, x: f32, row: &Rect, title: &str, about: &str, when: &str) {
    let ui = &mut *ctx.ui;
    let t = ui.th();
    let right = row.r() - 16.0;
    let w = txta(ui, ty::CAPTION, right, row.y + 11.0, when, t.text_faint, Align::Right, 0.0);
    txta(ui, ty::BODY_STRONG, x, row.y + 9.0, title, t.text, Align::Left, maxf(20.0, right - w - 10.0 - x));
    txta(ui, ty::CAPTION, x, row.y + 29.0, about, t.text_muted, Align::Left, right - x);
}

/// Everything of now. Which one was chosen.
fn list_of_now(ctx: &mut Ctx<'_>, all: &[(&PlayerRecord, &Evidence)], view: Rect) -> Option<usize> {
    let sid = hash_id("replays-now");
    let ids: Vec<u64> =
        all.iter().map(|(p, e)| hash_id_seed("replay-row", hash_bytes(&p.key) ^ e.tick as u64)).collect();
    let open = |ctx: &Ctx<'_>, p: &PlayerRecord, e: &Evidence| {
        let clip = p.evidence.iter().find(|x| x.id == ctx.state.replay.evidence).and_then(|x| p.clip_at(x.tick));
        ctx.state.replay.player == p.key && clip.is_some_and(|c| c.index_of(e.tick).is_some())
    };
    let at = all.iter().position(|(p, e)| open(ctx, p, e));
    let mut chosen = arrows(ctx.ui, &ids, at, sid, view.h);
    let off = begin_scroll(ctx.ui, sid, view);
    for (i, (p, ev)) in all.iter().enumerate() {
        let row = Rect::new(view.x, view.y + off + 2.0 + ROW * i as f32, view.w, 56.0);
        if row.b() < view.y || row.y > view.b() {
            continue;
        }
        if row_ground(ctx, ids[i], &row, at == Some(i)) {
            chosen = Some(i);
        }
        player_avatar(ctx, p, Rect::new(row.x + 14.0, row.cy() - 16.0, 32.0, 32.0), Color::new(0.0, 0.0, 0.0, 0.0));
        let check = ctx.e.checks()[ev.check as usize].base.name;
        let title = format!("{} \u{b7} {check}", s(&p.name));
        lines(ctx, row.x + 58.0, &row, &title, &s(&ev.summary), &ago_label(ctx.now_ms, ev.time_ms));
    }
    end_scroll(ctx.ui, sid, view, 2.0 + ROW * all.len() as f32 + 6.0);
    chosen
}

/// The profiles, and below the open one its replays. A click opens a profile, or one of its replays.
fn list_of_kept(ctx: &mut Ctx<'_>, all: &[Kept], opened: Option<&PlayerRecord>, view: Rect) -> Option<u64> {
    let sid = hash_id("replays-kept");
    let t = ctx.ui.th();
    let mut chosen = None;
    let off = begin_scroll(ctx.ui, sid, view);
    let mut y = view.y + off + 2.0;
    for k in all {
        let row = Rect::new(view.x, y, view.w, 56.0);
        y += ROW;
        let this = ctx.state.replays_file == k.id;
        if row.b() >= view.y && row.y <= view.b() {
            let id = hash_id_seed("replay-file", hash_id(&k.id));
            if row_ground(ctx, id, &row, false) && !this {
                ctx.state.replays_file.clone_from(&k.id);
                ctx.state.replay.evidence = 0;
            }
            let icon = if this { Icon::ChevronDown } else { Icon::ChevronRight };
            draw_icon(&mut ctx.ui.r, icon, row.x + 20.0, row.cy() - 8.0, 16.0, t.text_muted, 1.8);
            lines(ctx, row.x + 50.0, &row, &s(&k.name), &k.about, &epoch_ago_label(k.epoch_ms));
        }
        let Some(p) = opened.filter(|_| this) else { continue };
        let shown = p.evidence.iter().find(|e| e.id == ctx.state.replay.evidence).and_then(|e| p.clip_at(e.tick));
        let shown = shown.map(|c| c.tick);
        for ev in clips(p) {
            let row = Rect::new(view.x + 34.0, y, view.w - 34.0, 34.0);
            y += 36.0;
            let id = hash_id_seed("replay-of-file", hash_id(&k.id) ^ ev.id);
            if row_ground(ctx, id, &row, p.clip_at(ev.tick).map(|c| c.tick) == shown) {
                chosen = Some(ev.id);
            }
            let check = ctx.e.checks()[ev.check as usize].base.name;
            let l = format!("{check} \u{b7} {}", s(&ev.summary));
            txta(ctx.ui, ty::SMALL, row.x + 16.0, row.y + 8.0, &l, t.text_muted, Align::Left, row.w - 30.0);
        }
    }
    end_scroll(ctx.ui, sid, view, y - (view.y + off) + 6.0);
    chosen
}

/// Opens this one of the player's replays, or without one the newest, which waits for the user.
fn choose(ctx: &mut Ctx<'_>, p: &PlayerRecord, evidence: Option<u64>) {
    if let Some(id) = evidence {
        replay::open(ctx, p, id);
    } else if let Some(ev) = clips(p).first() {
        replay::open(ctx, p, ev.id);
        ctx.state.replay.playing = false;
    }
}

fn nothing(ctx: &mut Ctx<'_>, rc: Rect, title: &str, body: &str) {
    card(ctx.ui, rc, false, -1.0);
    empty_state(ctx.ui, rc, Icon::Play, title, body);
}

pub fn draw(ctx: &mut Ctx<'_>, area: Rect) {
    let top = page_header(ctx.ui, area, "Replays", page_purpose(Page::Replays));
    let label = "Replay settings";
    let bw = button_width(ctx.ui, label, true);
    let rc = Rect::new(area.r() - bw, area.y - 2.0, bw, 32.0);
    if button(ctx.ui, hash_id("replays-settings"), rc, label, ButtonKind::Ghost, Some(Icon::Settings)) {
        ctx.navigate(Page::Settings);
        ctx.state.settings_section = section_by_name("Recordings");
        return;
    }
    record_button(ctx, rc.x - 8.0, rc.y);
    let rail = Rect::new(area.x, top, clampf(area.w * 0.32, 230.0, 300.0), area.b() - top);
    let main = Rect::new(rail.r() + 14.0, top, area.r() - rail.r() - 14.0, area.b() - top);
    card(ctx.ui, rail, false, -1.0);
    let films = crate::host::films(ctx.host);
    let narrow = rail.w < 270.0;
    let mut tabs = [if narrow { "Now" } else { "This session" }, "Kept"].map(String::from).to_vec();
    if films.supported {
        tabs.push(if narrow { "Matches" } else { "Full matches" }.into());
    } else {
        ctx.state.replays_tab = ctx.state.replays_tab.min(1);
    }
    let bar = Rect::new(rail.x + 14.0, rail.y + 14.0, rail.w - 28.0, 28.0);
    if segmented(ctx.ui, hash_id("replays-tabs"), bar, &tabs, &mut ctx.state.replays_tab) {
        ctx.state.replay.evidence = 0;
    }
    let view = Rect::new(rail.x + 6.0, rail.y + 52.0, rail.w - 12.0, rail.h - 58.0);
    match ctx.state.replays_tab {
        0 => now(ctx, view, main),
        1 => of_the_disk(ctx, view, main),
        _ => matches_to_watch(ctx, &films, view, main),
    }
}

fn now(ctx: &mut Ctx<'_>, view: Rect, main: Rect) {
    let e = ctx.e;
    let mut all: Vec<(&PlayerRecord, &Evidence)> =
        e.session().players().iter().flat_map(|p| clips(p).into_iter().map(move |ev| (p, ev))).collect();
    all.sort_by(|a, b| b.1.time_ms.total_cmp(&a.1.time_ms));
    if all.is_empty() {
        empty_state(ctx.ui, view, Icon::Play, "No replays yet", "");
        if ctx.settings.get_bool("data.replays", true) {
            nothing(
                ctx,
                main,
                "Nothing to watch yet",
                "When a check finds something, the seconds around it appear here.",
            );
            return;
        }
        off(ctx, main, "Replays are off", "", "Turn on replays", "data.replays");
        return;
    }
    if let Some(i) = list_of_now(ctx, &all, view) {
        choose(ctx, all[i].0, Some(all[i].1.id));
    }
    let shown = |ctx: &Ctx<'_>| all.iter().find(|(p, _)| p.key == ctx.state.replay.player).map(|(p, _)| *p);
    let p = match shown(ctx).filter(|_| ctx.state.replay.evidence != 0) {
        Some(p) => p,
        None => {
            choose(ctx, all[0].0, None);
            all[0].0
        }
    };
    watched(ctx, p, main);
}

fn of_the_disk(ctx: &mut Ctx<'_>, view: Rect, main: Rect) {
    let all = kept(ctx);
    if all.is_empty() {
        empty_state(ctx.ui, view, Icon::Folder, "Nothing kept yet", "");
        nothing(
            ctx,
            main,
            "Nothing kept yet",
            "Flagged players of past matches appear here, and profiles that you save.",
        );
        return;
    }
    if !all.iter().any(|k| k.id == ctx.state.replays_file) {
        ctx.state.replays_file.clone_from(&all[0].id);
        ctx.state.replay.evidence = 0;
    }
    let file = ctx.state.replays_file.clone();
    let snap = match ctx.records.take_loaded(ctx.e, &file) {
        Ok(snap) => snap,
        Err(why) => {
            list_of_kept(ctx, &all, None, view);
            nothing(ctx, main, "This profile can't be opened", &why);
            return;
        }
    };
    let p = &snap.record;
    let chosen = list_of_kept(ctx, &all, Some(p), view);
    if ctx.state.replays_file == file {
        if chosen.is_some() || ctx.state.replay.evidence == 0 || ctx.state.replay.player != p.key {
            choose(ctx, p, chosen);
        }
        if clips(p).is_empty() {
            nothing(ctx, main, "No replay here", "This profile was kept without one.");
        } else {
            watched(ctx, p, main);
        }
    }
    ctx.records.put_back(snap);
}

/// Nothing to see here, for a setting is off: a button turns it on.
fn off(ctx: &mut Ctx<'_>, main: Rect, title: &str, body: &str, label: &str, key: &str) {
    nothing(ctx, main, title, body);
    let bw = button_width(ctx.ui, label, false);
    let rc = Rect::new(main.cx() - bw * 0.5, main.b() - 56.0, bw, 34.0);
    if button(ctx.ui, hash_id_seed("replays-on", hash_id(key)), rc, label, ButtonKind::Primary, None) {
        ctx.settings.set_key(ctx.host, key, 1.0);
        play(ctx.settings, Sound::Confirm);
    }
}

/// Records what is played now, whether or not matches are saved, until it is pressed again.
fn record_button(ctx: &mut Ctx<'_>, right: f32, y: f32) {
    let films = crate::host::films(ctx.host);
    if !films.supported {
        return;
    }
    let (label, icon) = if films.recording { ("Stop recording", Icon::Close) } else { ("Record now", Icon::Dot) };
    let bw = button_width(ctx.ui, label, true);
    let rc = Rect::new(right - bw, y, bw, 32.0);
    if button(ctx.ui, hash_id("replays-record"), rc, label, ButtonKind::Ghost, Some(icon)) {
        crate::host::set_trace_recording(ctx.host, !films.recording);
    }
}

/// What a replay is called: its file's name.
fn name_of(f: &FilmInfo) -> &str {
    f.file.strip_suffix(".vreplay").unwrap_or(&f.file)
}

/// The server's name, where it is known, and this.
fn of_server(f: &FilmInfo, what: &str) -> String {
    if f.server.is_empty() { what.to_string() } else { format!("{} \u{b7} {what}", f.server) }
}

/// The recorded matches, which the game itself plays again.
fn matches_to_watch(ctx: &mut Ctx<'_>, films: &FilmsInfo, view: Rect, main: Rect) {
    if films.list.is_empty() {
        empty_state(ctx.ui, view, Icon::Play, "No matches yet", "");
        if films.recording {
            nothing(ctx, main, "Saving this match", "It appears here when it ends.");
        } else if ctx.settings.get_bool("data.films", false) {
            nothing(ctx, main, "No matches yet", "Your next match is recorded.");
        } else {
            let body = "Save them as replays and walk around in them again, in Minecraft.";
            off(ctx, main, "Matches are not saved", body, "Save matches as replays", "data.films");
        }
        return;
    }
    let at = films.list.iter().position(|f| f.file == ctx.state.replays_match).unwrap_or(0);
    let sid = hash_id("replays-matches");
    let ids: Vec<u64> = films.list.iter().map(|f| hash_id_seed("replay-match", hash_id(&f.file))).collect();
    let mut chosen = arrows(ctx.ui, &ids, Some(at), sid, view.h);
    let off = begin_scroll(ctx.ui, sid, view);
    for (i, f) in films.list.iter().enumerate() {
        let row = Rect::new(view.x, view.y + off + 2.0 + ROW * i as f32, view.w, 56.0);
        if row.b() < view.y || row.y > view.b() {
            continue;
        }
        if row_ground(ctx, ids[i], &row, at == i) {
            chosen = Some(i);
        }
        let long = format_clock(f.length_ms / 1000.0);
        let about = of_server(f, &format!("{long} \u{b7} {}", epoch_ago_label(f.when)));
        let t = ctx.ui.th();
        let (x, mut right) = (row.x + 18.0, row.r() - 16.0);
        if f.kept {
            right -= 24.0;
            draw_icon(&mut ctx.ui.r, Icon::Save, right + 8.0, row.cy() - 8.0, 16.0, t.text_muted, 1.6);
        }
        txta(ctx.ui, ty::BODY_STRONG, x, row.y + 9.0, name_of(f), t.text, Align::Left, right - x);
        txta(ctx.ui, ty::CAPTION, x, row.y + 29.0, &about, t.text_muted, Align::Left, right - x);
    }
    end_scroll(ctx.ui, sid, view, 2.0 + ROW * films.list.len() as f32 + 6.0);
    let at = chosen.unwrap_or(at);
    ctx.state.replays_match.clone_from(&films.list[at].file);
    match_to_watch(ctx, films, &films.list[at], main);
}

/// A button that wants a second click within three seconds. Whether it was clicked then. Without a width it is as wide as its label.
fn twice(ctx: &mut Ctx<'_>, id: u64, mut rc: Rect, labels: [&str; 2], kinds: [ButtonKind; 2], icon: Icon) -> bool {
    let armed_id = hash_id_seed("replays-armed", id);
    let armed = ctx.ui.time - f64::from(*ctx.ui.value(armed_id, -100.0)) < 3.0;
    let n = usize::from(armed);
    if rc.w == 0.0 {
        rc.w = button_width(ctx.ui, labels[n], true);
    }
    if !button(ctx.ui, id, rc, labels[n], kinds[n], Some(icon)) {
        return false;
    }
    let now = ctx.ui.time as f32;
    *ctx.ui.value(armed_id, -100.0) = if armed { -100.0 } else { now };
    armed
}

const WATCH: [&str; 2] = ["Watch in Minecraft", "Leave and watch"];

pub fn watch_width(ui: &mut Ui) -> f32 {
    WATCH.iter().map(|l| button_width(ui, l, true)).fold(0.0, maxf)
}

/// Starts a recorded match in the game. On a server it takes a second click, for the game leaves it.
pub fn watch_button(ctx: &mut Ctx<'_>, films: &FilmsInfo, f: &FilmInfo, rc: Rect) {
    let id = hash_id_seed("replays-watch", hash_id(&f.file));
    let primary = ButtonKind::Primary;
    let watch = if films.opening {
        ctx.ui.disabled = true;
        button(ctx.ui, id, rc, "Opening\u{2026}", primary, Some(Icon::Play));
        ctx.ui.disabled = false;
        false
    } else if films.leaves {
        twice(ctx, id, rc, WATCH, [primary; 2], Icon::Play)
    } else {
        button(ctx.ui, id, rc, WATCH[0], primary, Some(Icon::Play))
    };
    if watch {
        crate::host::watch_film(ctx.host, &f.file);
        play(ctx.settings, Sound::Confirm);
    }
}

/// The recording of the match that began then and was so long, if there is one: the one that has the most of it.
pub fn film_of(films: &FilmsInfo, when: f64, length_ms: f64) -> Option<&FilmInfo> {
    let both = |f: &FilmInfo| (when + length_ms).min(f.when + f.length_ms) - when.max(f.when);
    let of = |f: &&FilmInfo| both(f) > 0.5 * length_ms.min(f.length_ms) && both(f) > 0.0;
    films.list.iter().filter(of).max_by(|a, b| both(a).total_cmp(&both(b)))
}

/// The replay's name with a pencil beside it, or the field to type another one: Enter saves it, Esc does not. Empty: as it was called first.
fn name_line(ctx: &mut Ctx<'_>, f: &FilmInfo, x: f32, y: f32, w: f32) {
    let t = ctx.ui.th();
    let id = hash_id("replays-name");
    let Some((file, mut typed)) = ctx.state.replays_rename.take().filter(|(file, _)| *file == f.file) else {
        let nw = txta(ctx.ui, ty::HEADING, x, y, name_of(f), t.text, Align::Left, w - 40.0);
        let pencil = Rect::new(x + nw + 8.0, y + 1.0, 28.0, 28.0);
        if icon_button(ctx.ui, hash_id("replays-rename"), pencil, Icon::Edit, "Rename", false) {
            ctx.state.replays_rename = Some((f.file.clone(), name_of(f).to_string()));
            ctx.ui.focus = id;
            // (With the keyboard, too, what is typed goes there.)
            ctx.ui.kb_focus = id;
        }
        return;
    };
    let given_up = ctx.ui.input.keys.iter().any(|k| k.down && k.vk == vk::ESCAPE);
    let at = Rect::new(x, y - 1.0, minf(w, 460.0), 32.0);
    text_field(ctx.ui, id, at, &mut typed, "Empty: its first name", Icon::Edit, false, 80);
    if ctx.ui.focus == id {
        ctx.state.replays_rename = Some((file, typed));
    } else if !given_up && typed != name_of(f) && crate::host::rename_film(ctx.host, &f.file, &typed) {
        // (It has another file now.)
        let list = crate::host::films(ctx.host).list;
        if let Some(now) = list.iter().find(|n| n.when == f.when) {
            ctx.state.replays_match.clone_from(&now.file);
        }
        play(ctx.settings, Sound::Confirm);
    }
}

fn match_to_watch(ctx: &mut Ctx<'_>, films: &FilmsInfo, f: &FilmInfo, main: Rect) {
    let t = ctx.ui.th();
    card(ctx.ui, main, false, -1.0);
    let (x, w) = (main.x + 22.0, main.w - 44.0);
    name_line(ctx, f, x, main.y + 14.0, w);
    let mode = mode_name(&f.mode);
    let sub =
        of_server(f, &if mode.is_empty() { date_text(f.when) } else { format!("{mode} \u{b7} {}", date_text(f.when)) });
    txta(ctx.ui, ty::SMALL, x, main.y + 48.0, &sub, t.text_muted, Align::Left, w);
    let cells = [
        ("Length", format_clock(f.length_ms / 1000.0), t.text),
        ("Size", format!("{:.1} MB", f.bytes as f64 / f64::from(1 << 20)), t.text),
    ];
    figures(ctx.ui, Rect::new(x, main.y + 82.0, minf(w, 260.0), 40.0), &cells);

    let y = main.y + 146.0;
    let key = hash_id(&f.file);
    let bw = watch_width(ctx.ui);
    watch_button(ctx, films, f, Rect::new(x, y, bw, 34.0));
    let (keep, tip) = if f.kept {
        ("Kept", "This replay stays when the oldest ones are deleted. Click to let it go.")
    } else {
        ("Keep", "Never delete this replay to make room.")
    };
    let kw = button_width(ctx.ui, keep, true);
    let rc = Rect::new(x + bw + 10.0, y, kw, 34.0);
    let kind = if f.kept { ButtonKind::Secondary } else { ButtonKind::Ghost };
    if button(ctx.ui, hash_id_seed("replays-keep", key), rc, keep, kind, Some(Icon::Save)) {
        crate::host::keep_film(ctx.host, &f.file, !f.kept);
        play(ctx.settings, Sound::Confirm);
    }
    ctx.ui.tooltip(hash_id("replays-keep-tip"), &rc, tip.into());
    let labels = ["Delete", "Click again to delete"];
    let rc = Rect::new(rc.r() + 8.0, y, 0.0, 34.0);
    let kinds = [ButtonKind::Ghost, ButtonKind::Danger];
    if twice(ctx, hash_id_seed("replays-delete", key), rc, labels, kinds, Icon::Trash) {
        crate::host::delete_film(ctx.host, &f.file);
        ctx.state.replays_match.clear();
        return;
    }
    let (line, color) = if !films.problem.is_empty() {
        (format!("It did not open: {}", films.problem), t.sev_alert)
    } else if films.leaves {
        ("You leave the server you are on.".to_string(), t.text_muted)
    } else {
        return;
    };
    txta(ctx.ui, ty::SMALL, x, y + 46.0, &line, color, Align::Left, w);
}

/// The open replay; its button leads to the profile.
fn watched(ctx: &mut Ctx<'_>, p: &PlayerRecord, main: Rect) {
    let evidence = ctx.state.replay.evidence;
    if replay::draw(ctx, p, main) && ctx.state.replay.evidence == 0 {
        to_profile(ctx, p, evidence);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vigil_formats::clip::{Actor, Clip, Place};

    #[test]
    fn a_match_finds_its_recording() {
        let film = |n: f64, when, length_ms| FilmInfo { file: n.to_string(), when, length_ms, ..FilmInfo::default() };
        let list = vec![film(1.0, 100_000.0, 60_000.0), film(2.0, 0.0, 99_000.0)];
        let films = FilmsInfo { list, ..FilmsInfo::default() };
        let of = |when, length_ms| film_of(&films, when, length_ms).map(|f| f.file.as_str());
        assert_eq!(of(103_000.0, 58_000.0), Some("1"), "it was recorded from a little earlier on");
        assert_eq!(of(1_000.0, 97_000.0), Some("2"));
        assert_eq!(of(97_000.0, 4_000.0), None, "between the two");
        assert_eq!(of(400_000.0, 60_000.0), None);
    }

    /// One row for each clip, however much evidence it shows, and the newest first.
    #[test]
    fn a_clip_is_listed_once() {
        let clip = |tick| Clip {
            tick,
            actors: vec![Actor { name: Text::new(), places: vec![Place::default(); 20] }],
            ..Clip::default()
        };
        let evidence = |id, tick| Evidence { id, tick, ..replay::tests::evidence() };
        let mut p = PlayerRecord::default();
        p.evidence.extend([evidence(1, 5), evidence(2, 12), evidence(3, 50), evidence(4, 400)]);
        p.clips.extend([clip(0), clip(45)]);
        assert_eq!(clips(&p).iter().map(|e| e.id).collect::<Vec<_>>(), [3, 2], "the fourth is in no clip");
    }
}
