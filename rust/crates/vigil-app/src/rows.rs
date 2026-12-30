//! A setting's row on a page: its value as text, its height, the row itself, and which other setting has the same key.

use vigil_ui::anim::motion;
use vigil_ui::cpp::{clampf, maxf, minf};
use vigil_ui::font::{Align, type_ as ty};
use vigil_ui::gfx::Rect;
use vigil_ui::icons::{Icon, draw_icon};
use vigil_ui::widgets::{
    Ui, dropdown, format_number, hash_id, icon_button, info_icon, key_name, keybind, mix_id, number_box, segmented,
    slider, text_field, toggle, vk,
};

use crate::host::Host;
use crate::settings::{Setting, SettingType, Settings};
use crate::state::{lh, tw, txt, txta};

pub fn format_setting_value(s: &Setting, v: f64) -> String {
    let mut out = if s.ty == SettingType::Int { format_number(v, 0) } else { format_number(v, s.range.decimals) };
    let u = &s.range.unit;
    if !u.is_empty() {
        if u == "%" || u == "\u{b0}" || u == "x" {
            out += u;
        } else {
            out += " ";
            out += u;
        }
    }
    out
}

/// Key-binding conflicts: other Vigil bindings and Minecraft's default controls. Returns the message
/// and the other Vigil binding's index.
pub fn key_conflict(settings: &Settings, i: usize) -> (String, Option<usize>) {
    let s = settings.get(i);
    let code = s.i();
    if s.ty != SettingType::Key || code == 0 {
        return (String::new(), None);
    }
    for (j, sp) in settings.all().iter().enumerate() {
        if j == i || sp.ty != SettingType::Key || sp.i() != code {
            continue;
        }
        return (format!("Also bound to {}.", sp.label), Some(j));
    }
    const MINECRAFT: [(i32, &str); 27] = [
        (b'W' as i32, "Walk forward"),
        (b'A' as i32, "Strafe left"),
        (b'S' as i32, "Walk backward"),
        (b'D' as i32, "Strafe right"),
        (vk::SPACE, "Jump"),
        (vk::LSHIFT, "Sneak"),
        (vk::LCONTROL, "Sprint"),
        (b'E' as i32, "Inventory"),
        (b'Q' as i32, "Drop item"),
        (b'T' as i32, "Chat"),
        (0xBF, "Command"),
        (vk::TAB, "Player list"),
        (vk::F1, "Hide HUD"),
        (vk::F1 + 1, "Screenshot"),
        (vk::F1 + 2, "Debug screen"),
        (vk::F1 + 4, "Perspective"),
        (vk::F1 + 10, "Fullscreen"),
        (vk::ESCAPE, "Game menu"),
        (b'1' as i32, "Hotbar 1"),
        (b'2' as i32, "Hotbar 2"),
        (b'3' as i32, "Hotbar 3"),
        (b'4' as i32, "Hotbar 4"),
        (b'5' as i32, "Hotbar 5"),
        (b'6' as i32, "Hotbar 6"),
        (b'7' as i32, "Hotbar 7"),
        (b'8' as i32, "Hotbar 8"),
        (b'9' as i32, "Hotbar 9"),
    ];
    for (k, action) in MINECRAFT {
        if k == code {
            return (format!("Minecraft uses {} for {} by default.", key_name(code), action), None);
        }
    }
    (String::new(), None)
}

fn control_width(ui: &mut Ui, s: &Setting) -> f32 {
    match s.ty {
        SettingType::Bool => 40.0,
        // As wide as the longest choice needs.
        SettingType::Choice if s.choices.len() <= 4 => {
            let widest = s.choices.iter().map(|c| tw(ui, ty::SMALL_STRONG, c)).fold(0.0, maxf);
            minf(380.0, maxf(200.0, s.choices.len() as f32 * (widest + 18.0)))
        }
        SettingType::Choice => 300.0,
        SettingType::Key => 140.0,
        SettingType::Text => 280.0,
        _ => 250.0,
    }
}

/// Beside a control and its reset button.
const BESIDE_CONTROL: f32 = 64.0;
/// Beside a name: room for the sign that there is more to say.
const BESIDE_NAME: f32 = 26.0;
/// As short as a slider with its number becomes for the name beside it.
const SHORT_SLIDER: f32 = 180.0;

/// How the parts of a row stand to each other.
#[derive(Clone, Copy)]
struct Parts {
    /// The description's distance from the row's top, and its width.
    text_top: f32,
    text_w: f32,
    /// The room for the name.
    label_w: f32,
    control_w: f32,
    /// The distance of the control's middle from the row's top; beside the name and the description, the middle of
    /// the row.
    control: Option<f32>,
}

/// The description stands beside the control, or below it across a narrow row. A name that has no room beside its
/// control stands above it.
fn parts(ui: &mut Ui, s: &Setting, w: f32) -> Parts {
    let mut control_w = control_width(ui, s);
    let beside = w - control_w - BESIDE_CONTROL;
    if beside >= 180.0 {
        return Parts { text_top: 30.0, text_w: beside, label_w: beside, control_w, control: None };
    }
    let name = tw(ui, ty::BODY_STRONG, &s.label) + BESIDE_NAME;
    if matches!(s.ty, SettingType::Int | SettingType::Float) {
        control_w = clampf(w - BESIDE_CONTROL - name, SHORT_SLIDER, control_w);
    }
    let label_w = w - control_w - BESIDE_CONTROL;
    if name <= label_w + 0.5 {
        Parts { text_top: 40.0, text_w: w - 20.0, label_w, control_w, control: Some(20.0) }
    } else {
        Parts { text_top: 74.0, text_w: w - 20.0, label_w: w, control_w, control: Some(52.0) }
    }
}

/// What a setting does is shown completely, up to this many lines.
const DESCRIPTION_LINES: usize = 4;
const DESCRIPTION_GAP: f32 = 2.0;

/// The height of a row `w` wide without its warning.
fn row_height(ui: &mut Ui, s: &Setting, w: f32) -> f32 {
    let parts = parts(ui, s, w);
    let lines = ui.fonts.wrap(&ty::SMALL, &s.tooltip, parts.text_w).len().clamp(1, DESCRIPTION_LINES);
    parts.text_top + 24.0 + (lines - 1) as f32 * (lh(ui, ty::SMALL) + DESCRIPTION_GAP)
}

/// What a setting is without effect without: one of these switches has to be on.
fn needs(key: &str) -> &'static [&'static str] {
    match key {
        // (Alerts can have the pack of the touches, so that one does not wait for click sounds.)
        "ui.clickSounds" | "ui.soundPack" | "ui.alertSoundPack" | "ui.soundVolume" | "ui.alertSoundVolume" => {
            &["ui.sounds"]
        }
        "alerts.clickReport" => &["alerts.chat"],
        "data.replayBefore" | "data.replayAfter" => &["data.replays"],
        "data.recordRoom" => &["data.recordMatches"],
        "data.filmRoom" | "data.filmSmps" | "data.filmChat" => &["data.films"],
        "discord.game" | "discord.numbers" => &["discord.presence"],
        "mod.updatesItself" => &["mod.looksForUpdates"],
        "identity.autoLookup" => &["identity.skinDenick"],
        "identity.announce" => &["identity.skinDenick", "identity.numberDenick"],
        "general.anyServer" => &["general.monitoring"],
        _ if key.starts_with("highlight.") && key != "highlight.enabled" => &["highlight.enabled"],
        _ if key.starts_with("general.runIn.") || key.starts_with("general.judge.") => &["general.monitoring"],
        _ => &[],
    }
}

/// The switch that has to be on before this setting does anything, if it is off: its row is grey then.
pub fn waits_for(settings: &Settings, key: &str) -> Option<usize> {
    let off = |i: usize| settings.get(i).i() == 0;
    // A check's own settings, and what belongs to a utility.
    let mut own = None;
    if let Some((of, what)) = key.strip_prefix("checks.").and_then(|k| k.split_once('.'))
        && what != "enabled"
    {
        own = settings.index_of(&format!("checks.{of}.enabled"));
    } else if let Some((of, what)) = key.strip_prefix("utilities.").and_then(|k| k.split_once('.'))
        && what != "key"
    {
        own = settings.index_of(&format!("utilities.{of}"));
    }
    if let Some(i) = own.filter(|i| off(*i)) {
        return Some(i);
    }
    let all: Vec<usize> = needs(key).iter().filter_map(|k| settings.index_of(k)).collect();
    // (A switch can wait for another one itself.)
    match all[..] {
        [] => None,
        [first, ..] if all.iter().all(|i| off(*i)) => Some(first),
        [only] => waits_for(settings, &settings.get(only).key),
        _ => None,
    }
}

/// The height `setting_row` takes with the same width.
pub fn setting_row_height(ui: &mut Ui, settings: &Settings, i: usize, w: f32) -> f32 {
    let s = settings.get(i);
    let mut warn = s.warning_active && waits_for(settings, &s.key).is_none();
    if s.ty == SettingType::Key && !key_conflict(settings, i).0.is_empty() {
        warn = true;
    }
    row_height(ui, s, w) + if warn { 26.0 } else { 0.0 }
}

/// A complete control row generated from a registered setting. Returns (row height, edited).
pub fn setting_row(
    ui: &mut Ui,
    settings: &mut Settings,
    h: &mut dyn Host,
    i: usize,
    x: f32,
    y: f32,
    w: f32,
) -> (f32, bool) {
    let t = ui.th();
    let s = settings.get(i).clone();
    let id = hash_id(&s.key);
    let row_h = row_height(ui, &s, w);
    let (conflict, conflict_with) =
        if s.ty == SettingType::Key { key_conflict(settings, i) } else { (String::new(), None) };
    let waits = waits_for(settings, &s.key);
    let warn = s.warning_active && waits.is_none() || !conflict.is_empty();
    let warn_text = if !conflict.is_empty() { conflict.clone() } else { s.warning.clone() };
    let warn_h = if warn { 26.0 } else { 0.0 };
    let total_h = row_h + warn_h;
    let row = Rect::new(x, y, w, total_h);
    let hover_row = ui.hover(&row);
    let hv = ui.anim(mix_id(id, 9), if hover_row { 1.0 } else { 0.0 }, motion::HOVER);
    if hv > 0.01 {
        ui.r.round_rect(row.inset2(-8.0, 0.0), 10.0, t.surface_hover.alpha(0.55 * hv));
    }
    // Deep-link flash.
    if !ui.flash_key.is_empty() && ui.flash_key == s.key {
        ui.flash_y = y;
        let age = (ui.time - ui.flash_at) as f32;
        if age < 2.4 {
            let k = if age < 0.3 { age / 0.3 } else { clampf(1.0 - (age - 1.2) / 1.2, 0.0, 1.0) };
            ui.r.round_rect(row.inset2(-8.0, 0.0), 10.0, t.accent.with_alpha(0.14 * k));
            ui.r.round_rect_stroke(row.inset2(-8.0, 0.0), 10.0, 1.5, t.accent.with_alpha(0.6 * k));
        }
    }

    if let Some(first) = waits {
        let what = format!("Turn on \u{201c}{}\u{201d} first", settings.get(first).label);
        ui.tooltip(mix_id(id, 14), &row, what);
    }
    let grey = ui.anim(mix_id(id, 15), if waits.is_some() { 1.0 } else { 0.0 }, motion::REVEAL);
    ui.r.push_alpha(1.0 - 0.6 * grey);
    let before = ui.disabled;
    ui.disabled |= waits.is_some();

    let Parts { text_top, text_w, label_w, control_w, control } = parts(ui, &s, w);

    let label_x = x + 10.0;
    // (A folder's row says nothing below its name.)
    let alone = s.ty == SettingType::Text && s.tooltip.is_empty();
    let label_y = if alone { y + control.unwrap_or(row_h * 0.5) - 9.0 } else { y + 11.0 };
    // Modified marker.
    let modified = !s.is_default();
    let mv = ui.anim(mix_id(id, 10), if modified { 1.0 } else { 0.0 }, motion::REVEAL);
    if mv > 0.01 {
        ui.r.circle(x - 1.0, label_y + 8.0, 2.6 * mv, t.accent);
    }

    let lw = txta(ui, ty::BODY_STRONG, label_x, label_y, &s.label, t.text, Align::Left, label_w - BESIDE_NAME + 1.0);
    if ui.fonts.wrap(&ty::SMALL, &s.tooltip, text_w).len() > DESCRIPTION_LINES {
        info_icon(ui, mix_id(id, 11), label_x + lw + 7.0, y + 11.5, s.tooltip.clone());
    }
    let capturing = s.ty == SettingType::Key && ui.capture_key == mix_id(id, 4);
    let dragging = s.deferred && ui.active == mix_id(id, 2) && ui.input.down[0];
    if capturing {
        txta(
            ui,
            ty::SMALL,
            label_x,
            y + text_top,
            "Press the new key \u{b7} Esc cancels \u{b7} Backspace clears",
            t.accent,
            Align::Left,
            text_w,
        );
    } else if dragging {
        txta(ui, ty::SMALL, label_x, y + text_top, "Applies when you release", t.accent, Align::Left, text_w);
    } else {
        ui.fonts.draw_wrapped(
            &mut ui.r,
            &ty::SMALL,
            label_x,
            y + text_top,
            text_w,
            &s.tooltip,
            t.text_muted,
            DESCRIPTION_GAP,
            DESCRIPTION_LINES as i32,
        );
    }

    // Control.
    let cx = x + w - control_w;
    let cy = y + control.unwrap_or(row_h * 0.5);
    let mut edited = false;
    match s.ty {
        SettingType::Bool => {
            if toggle(ui, mix_id(id, 1), Rect::new(cx, cy - 11.0, 40.0, 22.0), s.b()) {
                settings.set(h, i, if s.b() { 0.0 } else { 1.0 });
                edited = true;
            }
        }
        SettingType::Int | SettingType::Float => {
            let mut v = s.value;
            let value_w = 74.0;
            if slider(
                ui,
                mix_id(id, 2),
                Rect::new(cx, cy - 8.0, control_w - value_w - 12.0, 16.0),
                &mut v,
                s.range.min,
                s.range.max,
                s.range.step,
                s.def,
                true,
            ) {
                settings.set(h, i, v);
                edited = true;
            }
            let vr = Rect::new(x + w - value_w, cy - 13.0, value_w, 26.0);
            let cur = settings.get(i).clone();
            let mut typed = cur.value;
            if number_box(
                ui,
                mix_id(id, 13),
                mix_id(id, 2),
                vr,
                &mut typed,
                s.range.min,
                s.range.max,
                s.range.step,
                &format_setting_value(&cur, cur.value),
                modified,
            ) {
                settings.set(h, i, typed);
                edited = true;
            }
        }
        SettingType::Choice => {
            let mut sel = s.i();
            let rc = Rect::new(cx, cy - 15.0, control_w, 30.0);
            let ch = if s.choices.len() <= 4 {
                segmented(ui, mix_id(id, 3), rc, &s.choices, &mut sel)
            } else {
                dropdown(ui, mix_id(id, 3), rc, &s.choices, &mut sel)
            };
            if ch {
                settings.set(h, i, f64::from(sel));
                edited = true;
            }
        }
        SettingType::Key => {
            let mut code = s.i();
            if keybind(ui, mix_id(id, 4), Rect::new(cx, cy - 15.0, control_w, 30.0), &mut code) {
                settings.set(h, i, f64::from(code));
                edited = true;
            }
        }
        SettingType::Text => {
            let mut text = s.text.clone();
            let secret = s.key.contains("Key") || s.key.contains("key");
            let masked = secret && ui.focus != mix_id(id, 6);
            let folder = s.key.starts_with("storage.");
            if text_field(
                ui,
                mix_id(id, 6),
                Rect::new(cx, cy - 15.0, control_w, 30.0),
                &mut text,
                if folder { "Vigil's own folder" } else { "Not set" },
                match s.key.as_str() {
                    "utilities.autoGlhf.message" | "utilities.autoGg.message" => Icon::Chat,
                    _ if secret => Icon::Keyboard,
                    _ if folder => Icon::Folder,
                    _ => Icon::Search,
                },
                masked,
                if folder { 400 } else { 96 },
            ) {
                settings.set_text(h, i, &text);
                edited = true;
            }
        }
    }

    // Reset to default (appears when modified).
    if mv > 0.01 {
        let rr = Rect::new(cx - 36.0, cy - 14.0, 28.0, 28.0);
        ui.r.push_alpha(mv);
        let def = match s.ty {
            SettingType::Bool => (if s.def != 0.0 { "On" } else { "Off" }).to_string(),
            SettingType::Choice => {
                if s.def >= 0.0 && s.def < s.choices.len() as f64 {
                    s.choices[s.def as usize].clone()
                } else {
                    String::new()
                }
            }
            SettingType::Key => key_name(crate::settings::trunc_d(s.def)),
            SettingType::Text => {
                if s.text_def.is_empty() {
                    "empty".to_string()
                } else {
                    s.text_def.clone()
                }
            }
            _ => format_setting_value(&s, s.def),
        };
        if icon_button(ui, mix_id(id, 5), rr, Icon::Reset, &format!("Reset to default \u{b7} {def}"), false) && modified
        {
            settings.reset(h, i);
            edited = true;
        }
        ui.r.pop_alpha();
    }

    if warn {
        let wy = y + row_h - 4.0;
        draw_icon(&mut ui.r, Icon::Warning, label_x, wy, 14.0, t.sev_notice, 1.5);
        let tw = txta(
            ui,
            ty::SMALL,
            label_x + 20.0,
            wy,
            &warn_text,
            if t.light { t.sev_notice.darker(0.2) } else { t.sev_notice },
            Align::Left,
            w - 140.0,
        );
        if let Some(j) = conflict_with {
            let lbl = format!("Clear {}", settings.get(j).label);
            let br = Rect::new(label_x + 30.0 + tw, wy - 4.0, ui.fonts.width(&ty::SMALL_STRONG, &lbl) + 16.0, 22.0);
            let (clicked, bh, _) = ui.pressable(mix_id(id, 12), &br);
            if clicked {
                settings.set(h, j, 0.0);
            }
            ui.r.round_rect(br, 6.0, t.sev_notice.with_alpha(if bh { 0.22 } else { 0.12 }));
            let l = lh(ui, ty::SMALL_STRONG);
            txta(
                ui,
                ty::SMALL_STRONG,
                br.cx(),
                br.cy() - l * 0.5,
                &lbl,
                if t.light { t.sev_notice.darker(0.25) } else { t.sev_notice },
                Align::Center,
                0.0,
            );
        }
    }
    let _ = txt;
    ui.disabled = before;
    ui.r.pop_alpha();
    (total_h, edited)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_setting_waits_for_its_switch() {
        let setting = |(key, value): (&str, f64)| Setting { key: key.into(), value, ..Setting::default() };
        let waits = |all: &[(&str, f64)], key: &str| {
            let s = Settings::from_list(all.iter().copied().map(setting).collect());
            waits_for(&s, key).map(|i| s.get(i).key.clone())
        };
        let on = |key: &str| Some(key.to_string());
        assert_eq!(waits(&[("ui.sounds", 0.0)], "ui.soundVolume"), on("ui.sounds"));
        assert_eq!(waits(&[("ui.sounds", 1.0)], "ui.soundVolume"), None);
        assert_eq!(waits(&[], "ui.soundVolume"), None, "a switch that this game does not have");
        assert_eq!(waits(&[("highlight.enabled", 0.0)], "highlight.enabled"), None);
        assert_eq!(waits(&[("highlight.enabled", 0.0)], "highlight.fill"), on("highlight.enabled"));
        assert_eq!(waits(&[("checks.reach.enabled", 0.0)], "checks.reach.limit"), on("checks.reach.enabled"));
        assert_eq!(waits(&[("utilities.autoGg", 0.0)], "utilities.autoGg.delay"), on("utilities.autoGg"));
        assert_eq!(waits(&[("utilities.autoGg", 0.0)], "utilities.autoGg.key"), None, "the key can turn it on");
        let either = |a, b| waits(&[("identity.skinDenick", a), ("identity.numberDenick", b)], "identity.announce");
        assert_eq!((either(0.0, 0.0), either(0.0, 1.0)), (on("identity.skinDenick"), None));
    }
}
