//! Something is wrong, or a cheater was missed: what is needed to look into it goes into one file, and an email to Vigil's maker is begun. The user
//! sends it; Vigil sends nothing.

use vigil_formats::storage;
use vigil_ui::font::{Align, type_ as ty};
use vigil_ui::gfx::Rect;
use vigil_ui::icons::Icon;
use vigil_ui::widgets::{
    ButtonKind, begin_scroll, button, button_width, card, divider, end_scroll, format_duration, format_number, hash_id,
    icon_button, section_header, toggle,
};

use crate::common::{page_header, page_purpose};
use crate::host::{self, CopyState, part};
use crate::pages::status::build_diagnostics_report;
use crate::state::{Ctx, Page, Then, txt, txta};

/// The setting is in the settings too: there with how much room they get.
const EVERY_MATCH: &str = "data.recordMatches";
/// Who reads it.
const ADDRESS: &str = "support@vigilclient.com";
/// Most mailboxes take no more than this with one email.
const MOST_BYTES: u64 = 20 << 20;

/// What can go into the file: its part, its name, and what is in it.
const PARTS: [(i32, &str, &str); 8] = [
    (part::REPORT, "Report", "Versions, settings, and errors. No names."),
    (part::LOGS, "Logs", "What Vigil did, with players' names."),
    (part::DETECTIONS, "Detections", "Whom Vigil flagged and why, with names."),
    (part::RECORDINGS, "Check recordings", "What the checks saw. No chat."),
    (part::RECORDS, "Records", "Players, your notes, past matches, profiles, and evidence cards."),
    (part::SETTINGS, "Settings", "All but your Bordic key."),
    (part::REPLAYS, "Replays", "Your saved matches, with names, and the chat if you keep it."),
    (part::DEVELOPER, "Developer recordings", "Everything between Vigil and the game, with names and chat."),
];

/// `text` as it stands in a link.
fn in_a_link(text: &str) -> String {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"-._~".contains(&b);
    text.bytes().map(|b| if plain(b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect()
}

/// The email's beginning. `there`: the file only has to be pasted.
fn email(version: &str, game: &str, there: bool) -> String {
    let how = if there {
        "Press Ctrl+V here to attach the file."
    } else {
        "Attach the zip file from the folder that opened."
    };
    let body = format!(
        "What happened?\r\n\r\n\r\nOn which server, and since when?\r\n\r\n\r\nIf somebody cheated: who, and with what?\r\n\r\n\r\n({how})\r\n"
    );
    let subject = format!("Vigil {version}, Minecraft {game}");
    format!("mailto:{ADDRESS}?subject={}&body={}", in_a_link(&subject), in_a_link(&body))
}

/// The file is there: what the user wanted of it happens now, once.
fn go_on(ctx: &mut Ctx<'_>, file: &str) {
    let Some(then) = ctx.state.help_then.take() else { return };
    let path = std::path::Path::new(file);
    let there = vigil_ui::sys::copy_file(path);
    ctx.state.help_file = Some((std::fs::metadata(path).map_or(0, |m| m.len()), there));
    if then == Then::Folder || !there {
        let folder = path.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        host::open_folder(ctx.host, &folder);
    }
    if then == Then::Email {
        let (version, _) = host::version(ctx.host);
        let game = host::runtime_status(ctx.host).game();
        host::open_folder(ctx.host, &email(&version, game.trim_start_matches("Minecraft "), there));
    }
}

/// What the card says under its title, and whether it is news.
fn words(ctx: &Ctx<'_>, copy: &CopyState) -> (String, bool) {
    if ctx.ui.time - ctx.state.record_note_at < 5.0 && !ctx.state.record_note.is_empty() {
        return (ctx.state.record_note.to_string(), true);
    }
    match (copy, ctx.state.help_file) {
        (CopyState::Working(percent), _) if ctx.state.help_then.is_some() => {
            (format!("Packing\u{2026} {percent} %"), false)
        }
        (CopyState::Failed(why), _) if ctx.state.help_then.is_some() => {
            (format!("The file could not be made: {why}"), true)
        }
        (CopyState::Done(_), Some((bytes, there))) => {
            let mb = format_number((bytes as f64 / f64::from(1 << 20)).max(0.1), 1);
            let next = if bytes > MOST_BYTES {
                "That is too big for most emails: put it on Google Drive or the like, and send the link."
            } else if there {
                "It is copied: press Ctrl+V in the email to attach it."
            } else {
                "Attach it from the folder that opened."
            };
            (format!("Your file is ready ({mb} MB). {next}"), true)
        }
        _ => (
            "Choose what to send. Vigil puts it into one file and opens an email; nothing is sent before you send it."
                .into(),
            false,
        ),
    }
}

fn send_card(ctx: &mut Ctx<'_>, x: f32, y: f32, w: f32) -> f32 {
    let t = ctx.ui.th();
    let ti = host::trace_info(ctx.host);
    if let CopyState::Done(file) = &ti.copy {
        go_on(ctx, file);
    }
    let working = matches!(ti.copy, CopyState::Working(_));
    let has_match = !host::films(ctx.host).list.is_empty();
    if ctx.state.help_tape.is_none() {
        let tapes = std::path::Path::new(&host::data_directory(ctx.host)).join(storage::DEVELOPER);
        let mut files = std::fs::read_dir(tapes).into_iter().flatten().flatten();
        ctx.state.help_tape = Some(files.any(|f| f.path().extension().is_some_and(|e| e == "vdev")));
    }
    let has_tape = ctx.state.help_tape == Some(true);
    let there = |part: i32| match part {
        part::RECORDINGS => ti.supported,
        part::REPLAYS => has_match,
        part::DEVELOPER => has_tape,
        _ => true,
    };
    let parts: Vec<_> = PARTS.iter().filter(|p| there(p.0)).collect();
    let all = parts.iter().fold(0, |all, p| all | p.0);
    // (Few have these: a row only for who chooses everything.)
    let seen = |part: i32| part != part::DEVELOPER || ctx.state.help_parts & part != 0;
    let parts: Vec<_> = parts.into_iter().filter(|p| seen(p.0)).collect();
    let (says, news) = words(ctx, &ti.copy);
    let color = if news { t.sev_clear } else { t.text_muted };
    let says_h = ctx.ui.fonts.wrap(&ty::SMALL, &says, w - 40.0).len() as f32 * (ty::SMALL.size + 6.0);
    let c = Rect::new(x, y, w, 58.0 + says_h + 44.0 * parts.len() as f32 + 64.0);
    card(ctx.ui, c, false, -1.0);
    section_header(ctx.ui, c.x + 20.0, c.y + 20.0, "SEND TO VIGIL", ADDRESS);
    let ui = &mut *ctx.ui;
    ui.fonts.draw_wrapped(&mut ui.r, &ty::SMALL, c.x + 20.0, c.y + 44.0, w - 40.0, &says, color, 3.0, 0);
    let mut row = c.y + 52.0 + says_h;
    for &&(bit, name, what) in &parts {
        divider(ctx.ui, c.x + 20.0, c.r() - 20.0, row);
        let on = ctx.state.help_parts & bit != 0;
        if toggle(ctx.ui, hash_id(name), Rect::new(c.x + 20.0, row + 11.0, 38.0, 22.0), on) {
            ctx.state.help_parts ^= bit;
        }
        let nw = txt(ctx.ui, ty::BODY_STRONG, c.x + 72.0, row + 12.0, name, if on { t.text } else { t.text_muted });
        let sx = c.x + 72.0 + f32::max(nw, 128.0) + 16.0;
        txta(ctx.ui, ty::SMALL, sx, row + 14.0, what, t.text_faint, Align::Left, c.r() - 20.0 - sx);
        row += 44.0;
    }
    divider(ctx.ui, c.x + 20.0, c.r() - 20.0, row);
    let chosen = ctx.state.help_parts & all;
    let (by, mut bx) = (row + 14.0, c.x + 20.0);
    let mut press = |ctx: &mut Ctx<'_>, id: &str, label: &str, kind: ButtonKind, icon: Icon| {
        let bw = button_width(ctx.ui, label, true);
        let at = Rect::new(bx, by, bw, 32.0);
        bx += bw + 8.0;
        button(ctx.ui, hash_id(id), at, label, kind, Some(icon))
    };
    let main = if chosen == 0 || working { ButtonKind::Ghost } else { ButtonKind::Primary };
    let mail = press(ctx, "help-email", "Write email", main, Icon::Export);
    let save = press(ctx, "help-save", "Save as a file", ButtonKind::Ghost, Icon::Save);
    let every = press(
        ctx,
        "help-all",
        if chosen == all { "Choose nothing" } else { "Choose everything" },
        ButtonKind::Ghost,
        Icon::Check,
    );
    let address = press(ctx, "help-address", "Copy address", ButtonKind::Ghost, Icon::Copy);
    if every {
        ctx.state.help_parts = if chosen == all { 0 } else { all };
        // (Without names, nobody could say who in a recording is whom in the logs.)
        ctx.state.copy_names = chosen != all;
    }
    if address {
        vigil_ui::sys::copy_to_clipboard(ADDRESS.as_bytes());
        say(ctx, "The address is copied.");
    }
    if (mail || save) && chosen != 0 && !working {
        let names = if ctx.state.copy_names { part::NAMES } else { 0 };
        let report = build_diagnostics_report(ctx);
        if host::package(ctx.host, chosen | names, &report) {
            ctx.state.help_then = Some(if mail { Then::Email } else { Then::Folder });
            ctx.state.help_file = None;
            ctx.state.record_note_at = -100.0;
        } else {
            say(ctx, if ti.active { "Stop the recording first." } else { "The file could not be made." });
        }
    }
    c.h + 14.0
}

fn say(ctx: &mut Ctx<'_>, what: &'static str) {
    ctx.state.record_note = what;
    ctx.state.record_note_at = ctx.ui.time;
}

/// Records what Vigil sees, and makes a copy of it that can be given away. Its height, with the gap below; 0 outside of the game.
fn recording_card(ctx: &mut Ctx<'_>, x: f32, y: f32, w: f32) -> f32 {
    let t = ctx.ui.th();
    let mut ti = host::trace_info(ctx.host);
    // The other card tells of its own file.
    let other = ctx.state.help_then.is_some() || ctx.state.help_file.is_some();
    let working = matches!(ti.copy, CopyState::Working(_));
    if other {
        ti.copy = CopyState::Idle;
    }
    if !ti.supported {
        return 0.0;
    }
    let ui = &mut *ctx.ui;
    let record = if ti.active { "Stop recording" } else { "Record now" };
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
                "Check recordings",
                "A cheater was missed, or somebody was flagged wrongly? Record what the checks see, and send a copy. It holds no chat, and names only if you want."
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
    let every_match = ctx.settings.find(EVERY_MATCH).map(|s| s.b());
    let h = above + if every_match.is_some() { 88.0 } else { 44.0 };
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
            "Records what Vigil sees: positions, hits, items, and the chat. It stays on your computer. It stops by itself after {} minutes or \
             {} MB; Settings \u{203a} Data changes that.",
            limit("data.recordMinutes"),
            limit("data.recordSize"),
        ),
    );
    bx += b1 + 8.0;
    let kind = if ti.active || working { ButtonKind::Ghost } else { ButtonKind::Secondary };
    if button(ctx.ui, hash_id("record-send"), Rect::new(bx, by, b2, 32.0), send, kind, Some(Icon::Copy)) && !working {
        let names = ctx.state.copy_names;
        if host::copy_trace(ctx.host, names) {
            ctx.state.copied_names = names;
            ctx.state.help_then = None;
            ctx.state.help_file = None;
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
            "Makes a small copy of your last recording: names become Player1, Player2, and so on, and the chat is left out."
        }
        .to_string(),
    );
    bx += b2 + 8.0;
    let at = Rect::new(bx, by + 1.0, 30.0, 30.0);
    if icon_button(ctx.ui, hash_id("record-folder"), at, Icon::Folder, "Open the folder with the recordings", false) {
        let chosen = ctx.settings.find(storage::CHECKS.0).map_or(String::new(), |s| s.text.clone());
        let mut dir =
            storage::place(std::path::Path::new(&host::data_directory(ctx.host)), &chosen, storage::CHECKS.1).0;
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
        c.r() - 20.0 - sx,
    );
    if toggle(ui, id, Rect::new(c.x + 20.0, ty_ + 6.0, 38.0, 22.0), names) {
        ctx.state.copy_names = !names;
    }
    if let Some(on) = every_match {
        let y = ty_ + 44.0;
        divider(ctx.ui, c.x + 20.0, c.r() - 20.0, y - 2.0);
        let color = if on { t.text } else { t.text_muted };
        let ww = txt(ctx.ui, ty::SMALL, c.x + 66.0, y + 9.0, "Record every match", color);
        let sx = c.x + 66.0 + ww + 14.0;
        let says = "By itself. The oldest make room for new ones.";
        txta(ctx.ui, ty::CAPTION, sx, y + 10.0, says, t.text_faint, Align::Left, c.r() - 20.0 - sx);
        if toggle(ctx.ui, hash_id("record-every"), Rect::new(c.x + 20.0, y + 6.0, 38.0, 22.0), on) {
            ctx.settings.set_key(ctx.host, EVERY_MATCH, if on { 0.0 } else { 1.0 });
        }
    }
    h + 14.0
}

pub fn draw(ctx: &mut Ctx<'_>, area: Rect) {
    let top = page_header(ctx.ui, area, "Help", page_purpose(Page::Help));
    let sid = hash_id("help-scroll");
    let view = Rect::new(area.x, top, area.w, area.b() - top);
    let off = begin_scroll(ctx.ui, sid, view);
    let (mut y, w) = (top + off, area.w - 8.0);
    y += send_card(ctx, area.x, y, w);
    y += recording_card(ctx, area.x, y, w);
    end_scroll(ctx.ui, sid, view, y - (top + off));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_email_says_how_to_attach_the_file() {
        let link = email("1.0", "1.21.11", true);
        assert!(link.starts_with(
            "mailto:support@vigilclient.com?subject=Vigil%201.0%2C%20Minecraft%201.21.11&body=What%20happened%3F%0D%0A"
        ));
        assert!(link.contains("Ctrl%2BV") && link.is_ascii() && !link.contains(' '));
        assert!(!email("1.0", "1.8.9", false).contains("Ctrl"));
    }
}
