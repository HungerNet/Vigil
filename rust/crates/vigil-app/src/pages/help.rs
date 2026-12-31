//! Something is wrong, or a cheater was missed: what is needed to look into it goes into one file, and an email to Vigil's maker is begun. The user
//! sends it; Vigil sends nothing.

use vigil_formats::storage;
use vigil_ui::font::{Align, type_ as ty};
use vigil_ui::gfx::Rect;
use vigil_ui::icons::Icon;
use vigil_ui::widgets::{
    ButtonKind, begin_scroll, button, button_width, card, divider, end_scroll, format_number, hash_id, section_header,
    segmented, toggle,
};

use crate::common::{page_header, page_purpose};
use crate::host::{self, CopyState, part};
use crate::pages::status::build_diagnostics_report;
use crate::state::{Ctx, Page, Then, txt, txta};

/// Who reads it.
const ADDRESS: &str = "support@vigilclient.com";
/// Most mailboxes take no more than this with one email.
const MOST_BYTES: u64 = 20 << 20;

/// What can go into the file: its part, its name, and what is in it.
const PARTS: [(i32, &str, &str); 7] = [
    (part::REPORT, "Report", "Versions, settings, and errors. No names."),
    (part::LOGS, "Logs", "What Vigil did, with players' names."),
    (part::DETECTIONS, "Detections", "Whom Vigil flagged and why, with names."),
    (part::RECORDINGS, "Recordings", "Your matches, and what the checks saw. No chat."),
    (part::RECORDS, "Records", "Players, your notes, past matches, profiles, and evidence cards."),
    (part::SETTINGS, "Settings", "All but your Bordic key."),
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
    if ctx.state.help_tape.is_none() {
        let tapes = std::path::Path::new(&host::data_directory(ctx.host)).join(storage::DEVELOPER);
        let mut files = std::fs::read_dir(tapes).into_iter().flatten().flatten();
        ctx.state.help_tape = Some(files.any(|f| f.path().extension().is_some_and(|e| e == "vdev")));
    }
    let has_tape = ctx.state.help_tape == Some(true);
    let there = |part: i32| match part {
        part::RECORDINGS => ti.supported,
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
    let recordings = ctx.state.help_parts & part::RECORDINGS != 0 && ti.supported;
    let more = if recordings { 88.0 } else { 0.0 };
    let c = Rect::new(x, y, w, 58.0 + says_h + 44.0 * parts.len() as f32 + more + 64.0);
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
        if bit == part::RECORDINGS && recordings {
            row = of_recordings(ctx, &c, row);
        }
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
        (ctx.state.copy_names, ctx.state.help_all) = (chosen != all, chosen != all);
    }
    if address {
        vigil_ui::sys::copy_to_clipboard(ADDRESS.as_bytes());
        say(ctx, "The address is copied.");
    }
    if (mail || save) && chosen != 0 && !working {
        let names = if ctx.state.copy_names { part::NAMES } else { 0 };
        let last = if ctx.state.help_all { 0 } else { part::LAST };
        let report = build_diagnostics_report(ctx);
        if host::package(ctx.host, chosen | names | last, &report) {
            ctx.state.help_then = Some(if mail { Then::Email } else { Then::Folder });
            ctx.state.help_file = None;
            ctx.state.record_note_at = -100.0;
        } else {
            say(ctx, "The file could not be made.");
        }
    }
    c.h + 14.0
}

fn say(ctx: &mut Ctx<'_>, what: &'static str) {
    ctx.state.record_note = what;
    ctx.state.record_note_at = ctx.ui.time;
}

/// Which recordings, and whether the players' names are in them. Where the next row is.
fn of_recordings(ctx: &mut Ctx<'_>, c: &Rect, row: f32) -> f32 {
    let t = ctx.ui.th();
    let x = c.x + 72.0;
    divider(ctx.ui, x, c.r() - 20.0, row);
    txt(ctx.ui, ty::SMALL, x, row + 14.0, "Which ones", t.text_muted);
    let mut which = i32::from(ctx.state.help_all);
    let at = Rect::new(x + 144.0, row + 8.0, 180.0, 28.0);
    if segmented(ctx.ui, hash_id("help-which"), at, &["Last one", "All"].map(String::from), &mut which) {
        ctx.state.help_all = which == 1;
    }
    let row = row + 44.0;
    divider(ctx.ui, x, c.r() - 20.0, row);
    let names = ctx.state.copy_names;
    txt(ctx.ui, ty::SMALL, x, row + 14.0, "Player names", if names { t.text } else { t.text_muted });
    if toggle(ctx.ui, hash_id("help-names"), Rect::new(x + 144.0, row + 11.0, 38.0, 22.0), names) {
        ctx.state.copy_names = !names;
    }
    let says = if names { "Whoever gets the file can read them." } else { "Off: everybody is a number." };
    let (sx, color) = (x + 198.0, if names { t.sev_notice } else { t.text_faint });
    txta(ctx.ui, ty::SMALL, sx, row + 14.0, says, color, Align::Left, c.r() - 20.0 - sx);
    row + 44.0
}

pub fn draw(ctx: &mut Ctx<'_>, area: Rect) {
    let top = page_header(ctx.ui, area, "Help", page_purpose(Page::Help));
    let sid = hash_id("help-scroll");
    let view = Rect::new(area.x, top, area.w, area.b() - top);
    let off = begin_scroll(ctx.ui, sid, view);
    let h = send_card(ctx, area.x, top + off, area.w - 8.0);
    end_scroll(ctx.ui, sid, view, h);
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
