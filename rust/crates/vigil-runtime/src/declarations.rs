//! The settings the runtime registers, in the order the saved file and the frozen references have:
//!
//! * the engine's, from the engine's own declaration;
//! * the interface's, the utilities' and the identity tools';
//! * the runtime's own.
//!
//! They are held to the committed `tests/fixtures/ui-reference/settings-declarations.txt`.

use crate::game::presence;
use crate::registry::{SettingRange, Settings, Warn};
use vigil_detection::config::ParamView;
use vigil_detection::engine::Engine;
use vigil_detection::engine::clips::Span;
use vigil_detection::rules::Game;
use vigil_formats::config::{ParamType, Schema};

pub const VK_RSHIFT: i32 = 0xA1;

pub(crate) fn range(min: f64, max: f64, step: f64, decimals: i32, unit: &'static str) -> SettingRange {
    SettingRange { min, max, step, decimals, unit }
}

/// The seconds that the evidence replays keep; none when they are off.
pub fn replays(s: &Settings) -> Option<Span> {
    let seconds = |key, usual| s.get_number(key, usual);
    s.get_bool("data.replays", false)
        .then(|| Span::of_seconds(seconds("data.replayBefore", 10.0), seconds("data.replayAfter", 5.0)))
}

fn grp(s: &mut Settings, i: usize, group: &str, advanced: bool) -> usize {
    let m = s.meta(i);
    m.group = group.into();
    m.advanced = advanced;
    i
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

/// A setting's unit, kept for the process: one allocation per distinct unit the declaration uses.
fn intern(unit: &str) -> &'static str {
    static UNITS: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());
    let mut units = UNITS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(u) = units.iter().find(|u| **u == unit) {
        return u;
    }
    let u: &'static str = Box::leak(unit.into());
    units.push(u);
    u
}

/// What the engine for this version of Minecraft declares.
pub fn engine_declaration(game: Game) -> Schema {
    Engine::of(game).schema().clone()
}

/// The engine's settings from its declaration. A parameter that the document marks `warns` asks the engine whether a value is
/// worth a warning.
pub fn register_engine_settings(s: &mut Settings, schema: &Schema) {
    let warns = Engine::declared_as(&schema.to_json()).map_or_else(Vec::new, |e| e.warn_predicates().to_vec());
    for (n, p) in schema.params.iter().enumerate() {
        let (key, label, tooltip) = (text(&p.key), text(&p.label), text(&p.tooltip));
        let unit = intern(std::str::from_utf8(&p.unit).unwrap_or(""));
        let r = range(p.min, p.max, p.step, p.decimals, unit);
        let i = match p.ty {
            ParamType::Bool => s.add_bool(&key, &label, p.default != 0.0, &tooltip),
            ParamType::Int => s.add_int(&key, &label, p.default as i32, r, &tooltip),
            ParamType::Float => s.add_float(&key, &label, p.default, r, &tooltip),
            ParamType::Choice => {
                s.add_choice(&key, &label, p.default as i32, p.choices.iter().map(|c| text(c)).collect(), &tooltip)
            }
        };
        let m = s.meta(i);
        m.group = text(&p.group);
        m.advanced = p.advanced;
        if !p.warning.is_empty() {
            m.warning = text(&p.warning);
        }
        if let Some(warns) = warns.get(n).copied().flatten() {
            m.warn_when = Some(Warn::new(move |reg, i| warns(ParamView { value: reg.get(i).value })));
        }
    }
}

const THEMES: [&str; 9] = ["Midnight", "Vesper", "Obsidian", "Glacier", "Aurora", "Verdant", "Dusk", "Paper", "Signal"];

fn names(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| (*s).to_string()).collect()
}

/// The interface's sounds: whether, which, and how loud.
fn register_sound_settings(s: &mut Settings) {
    let mode = s.add_choice(
        "ui.sounds",
        "Interface sounds",
        0,
        names(&["Off", "On"]),
        "Short, quiet sounds when something happens out of view: a detection notification, the match briefing, a \
         confirmation or exemption you made, a saved or imported profile, or an error. With click sounds, in the menu too.",
    );
    s.meta(mode).group = "Accessibility".into();
    let off = "Interface sounds are off; this applies when they are on.";
    let below = |s: &mut Settings, i: usize| {
        let m = s.meta(i);
        m.group = "Accessibility".into();
        m.warning = off.into();
        m.warn_when = Some(Warn::new(move |reg, _| reg.get(mode).i() == 0));
    };
    let i = s.add_bool(
        "ui.clickSounds",
        "Click sounds",
        true,
        "Soft clicks in Vigil's menu too: buttons, switches, sliders, and when it opens and closes.",
    );
    below(s, i);
    let i = s.add_choice(
        "ui.soundPack",
        "Sounds for touches",
        0,
        names(&vigil_ui::sound::Pack::NAMES),
        "What clicks, switches and sliders sound like, and opening and closing. You hear the new pack as soon as you choose it.",
    );
    below(s, i);
    let packs: Vec<&str> = std::iter::once("Same as touches").chain(vigil_ui::sound::Pack::NAMES).collect();
    let i = s.add_choice(
        "ui.alertSoundPack",
        "Sounds for alerts",
        0,
        names(&packs),
        "What alerts and messages sound like. You hear the new pack as soon as you choose it.",
    );
    below(s, i);
    let i = s.add_float(
        "ui.soundVolume",
        "Sound volume",
        0.5,
        range(0.05, 1.0, 0.05, 2, ""),
        "Loudness of interface sounds, relative to your system volume.",
    );
    below(s, i);
}

/// `utilities::registerSettings`.
fn register_utility_settings(s: &mut Settings) {
    let u = "Utilities";
    let i = s.add_bool(
        "utilities.autoWho",
        "Auto Who",
        false,
        "Sends /who as soon as a game starts so you see everyone in the lobby.",
    );
    grp(s, i, u, false);
    let i = s.add_int(
        "utilities.autoWho.delay",
        "Delay",
        400,
        range(0.0, 3000.0, 50.0, 0, "ms"),
        "Wait this long after the game-start message before sending /who.",
    );
    grp(s, i, u, true);
    let i =
        s.add_key("utilities.autoWho.key", "Toggle Auto Who", 0, "Keyboard shortcut that turns Auto Who on or off.");
    grp(s, i, u, true);
    // Later versions of the game never send the shop's middle click for a player in survival: there Vigil has no Fast Buy, and what 1.8.9
    // has set stays in the file.
    if !crate::names::is_modern() {
        let i = s.add_bool(
            "utilities.fastBuy",
            "Fast Buy",
            false,
            "In the Bed Wars Quick Buy menu, a left click buys instantly (it is sent as the shop's middle-click purchase).",
        );
        grp(s, i, u, false);
        let i = s.add_key(
            "utilities.fastBuy.key",
            "Toggle Fast Buy",
            0,
            "Keyboard shortcut that turns Fast Buy on or off.",
        );
        grp(s, i, u, true);
    }
    let i = s.add_bool(
        "utilities.partyChat",
        "Party Detector",
        false,
        "In Bed Wars pre-game lobbies, groups the \"has joined\" and \"has quit\" lines that arrive together and reports \
         the party size.",
    );
    grp(s, i, u, false);
    let i = s.add_key(
        "utilities.partyChat.key",
        "Toggle Party Detector",
        0,
        "Keyboard shortcut that turns the Party Detector on or off.",
    );
    grp(s, i, u, true);
    let i = s.add_bool(
        "utilities.partyQueue",
        "Party Queue Detector",
        false,
        "When you join a Bed Wars queue on a busy server, finds parties from players that were spawned with \
         consecutive entity ids.",
    );
    grp(s, i, u, false);
    let i = s.add_key(
        "utilities.partyQueue.key",
        "Toggle Party Queue Detector",
        0,
        "Keyboard shortcut that turns the Party Queue Detector on or off.",
    );
    grp(s, i, u, true);
    let i = s.add_bool(
        "utilities.announce",
        "Announce in chat",
        true,
        "Print utility results (parties found, /who sent) as a Vigil chat line. Results always appear on the \
         Utilities page.",
    );
    grp(s, i, u, false);
    let i = s.add_bool(
        "utilities.autoGlhf",
        "Auto GLHF",
        false,
        "Says \u{201c}glhf\u{201d} once when a match begins, not when you join one late.",
    );
    grp(s, i, u, false);
    let i = s.add_text(
        "utilities.autoGlhf.message",
        "Message",
        b"glhf",
        "What is said. On Hypixel it goes to everybody (/achat), not only to your team.",
    );
    grp(s, i, u, true);
    let i = s.add_int(
        "utilities.autoGlhf.delay",
        "Wait",
        1000,
        range(0.0, 5000.0, 100.0, 0, "ms"),
        "How long after the match begins it is said. If you have left the match by then, it is not.",
    );
    grp(s, i, u, true);
    let i =
        s.add_key("utilities.autoGlhf.key", "Toggle Auto GLHF", 0, "Keyboard shortcut that turns Auto GLHF on or off.");
    grp(s, i, u, true);
    let i = s.add_bool(
        "utilities.autoGg",
        "Auto GG",
        false,
        "Says \u{201c}gg\u{201d} once when the server announces the end of a match.",
    );
    grp(s, i, u, false);
    let i = s.add_text(
        "utilities.autoGg.message",
        "Message",
        b"gg",
        "What is said. On Hypixel it goes to everybody (/achat), not only to your team.",
    );
    grp(s, i, u, true);
    let i = s.add_int(
        "utilities.autoGg.delay",
        "Wait",
        1000,
        range(0.0, 5000.0, 100.0, 0, "ms"),
        "How long after the announcement it is said. If you are back in the lobby by then, it is not.",
    );
    grp(s, i, u, true);
    let i = s.add_key("utilities.autoGg.key", "Toggle Auto GG", 0, "Keyboard shortcut that turns Auto GG on or off.");
    grp(s, i, u, true);
    let i = s.add_bool(
        "utilities.matchSummary",
        "Match summary",
        false,
        "Shows a card after each match: how long it was, who was flagged, and which of them you reported.",
    );
    grp(s, i, u, false);
    let i = s.add_bool(
        "utilities.reportReminder",
        "Report reminder",
        false,
        "After a match, lists in chat the players you confirmed but have not reported yet. Click a name to report them.",
    );
    grp(s, i, u, false);
}

/// `identity::registerSettings`.
fn register_identity_settings(s: &mut Settings) {
    let g = "Identity";
    let i = s.add_bool(
        "identity.skinDenick",
        "Skin denicker",
        false,
        "Recognises nicked players and identifies the account that owns their skin. Looking up an owner contacts \
         Mojang's public profile service.",
    );
    grp(s, i, g, false);
    let i = s.add_bool(
        "identity.autoLookup",
        "Look up automatically",
        true,
        "Look up skin owners as soon as a nicked player is seen. When off, lookups happen only when you ask for one \
         in a player's Identity tab.",
    );
    grp(s, i, g, false);
    let i = s.add_bool(
        "identity.numberDenick",
        "Number denicker",
        false,
        "Works on Hypixel only: uses the lifetime counters Bed Wars announces (\"final #23,835\", \"bed #21,362\") to find candidate accounts \
         for nicked players. Requires your own Bordic API key.",
    );
    grp(s, i, g, false);
    let i = s.add_text(
        crate::secrets::KEY,
        "Bordic API key",
        b"",
        "Your personal key for the number denicker (Hypixel only). Stored only in Vigil's configuration file and sent only to Bordic.",
    );
    grp(s, i, g, false);
    let i = s.add_bool(
        "identity.announce",
        "Announce in chat",
        true,
        "Print a Vigil chat line when a nicked player is identified.",
    );
    grp(s, i, g, true);
}

/// `shadow::registerInterfaceSettings`.
pub fn register_interface_settings(s: &mut Settings) {
    let mut themes = names(&THEMES);
    themes.push("Custom".into());
    let i = s.add_choice("ui.theme", "Theme", 0, themes, "The overall look of Vigil.");
    grp(s, i, "Appearance", false);
    let i = s.add_choice(
        "ui.accent",
        "Accent",
        0,
        names(&["Theme", "Iris", "Gold", "Mint", "Coral", "Violet", "Sky"]),
        "Accent color used for focus, selection and charts. \"Theme\" keeps each theme's own signature color.",
    );
    grp(s, i, "Appearance", false);
    let i = s.add_float(
        "ui.scale",
        "Interface scale",
        1.0,
        range(0.5, 2.0, 0.05, 2, "x"),
        "Size of the Vigil interface relative to the game window. It grows only as far as the window has room for it.",
    );
    grp(s, i, "Appearance", false);
    s.meta(i).deferred = true;
    let i = s.add_choice(
        "ui.motion",
        "Motion",
        0,
        names(&["Full", "Reduced", "Off"]),
        "Reduced keeps state changes but removes travel and overshoot. Off disables animation.",
    );
    grp(s, i, "Accessibility", false);
    let i = s.add_choice(
        "ui.contrast",
        "Text contrast",
        0,
        names(&["Standard", "Higher"]),
        "Higher lifts secondary text, captions and borders in every theme, for readability on bright screens or at a \
         distance.",
    );
    grp(s, i, "Accessibility", false);
    let i = s.add_choice(
        "ui.focusRing",
        "Keyboard focus ring",
        0,
        names(&["When using the keyboard", "Always"]),
        "Tab and Shift+Tab move through every control; Enter or Space activates it; arrows adjust sliders, choices \
         and lists. The ring shows where you are.",
    );
    grp(s, i, "Accessibility", false);
    register_sound_settings(s);
    let i = s.add_float(
        "ui.blur",
        "Backdrop blur",
        1.0,
        range(0.0, 3.0, 0.05, 2, ""),
        "How strongly the game behind Vigil is blurred while the menu is open. Above 1 it also spreads farther, until only colors are left.",
    );
    grp(s, i, "Appearance", false);
    let i = s.add_float(
        "ui.toastSeconds",
        "Notification duration",
        6.0,
        range(2.0, 20.0, 0.5, 1, "s"),
        "How long on-screen detection notifications stay visible. Critical detections and notifications that \
         combine several checks stay a little longer.",
    );
    grp(s, i, "Alerts", false);
    let i = s.add_choice(
        "ui.toastPosition",
        "Notification position",
        0,
        names(&["Top right", "Top left", "Bottom right", "Bottom left", "Custom"]),
        "Where detection notifications appear on screen. \u{201c}Custom\u{201d} is the place you dragged them to with \u{201c}Move the overlay\u{201d}.",
    );
    grp(s, i, "Alerts", false);
    // Shares of the room that is left: 0 is the left or upper edge, 1 the right or lower one.
    for (key, usual) in [("ui.toastX", 1.0), ("ui.toastY", 0.0), ("ui.cardX", 0.5), ("ui.cardY", 0.0)] {
        let i = s.add_float(
            key,
            "Place on screen",
            usual,
            range(0.0, 1.0, 0.0001, 4, ""),
            "Set by dragging in \u{201c}Move the overlay\u{201d}.",
        );
        s.meta(i).group = String::new();
    }
    let i = s.add_choice(
        "ui.toastSize",
        "Notification size",
        0,
        names(&["Compact", "Detailed"]),
        "Compact says who, which check and why in two lines. Detailed adds how the confidence changed in the last minute.",
    );
    grp(s, i, "Alerts", false);
    let i = s.add_choice(
        "alerts.briefing",
        "Match briefing",
        1,
        names(&["Off", "On screen", "Screen and chat"]),
        "At the start of a match, lists the players to look out for: confirmed, watched, detected before or nicked.",
    );
    grp(s, i, "Alerts", false);
    let i = s.add_key(
        "ui.menuKey",
        "Open Vigil",
        VK_RSHIFT,
        "Opens Vigil in a world and over the title screen, pause menu, settings and server list, or a notification's player. \
         /vigil in chat works too.",
    );
    grp(s, i, "Keybinds", false);
    let i = s.add_bool("ui.onboarded", "Introduction seen", false, "Whether the first-run introduction was shown.");
    s.meta(i).group = String::new();
    let i = s.add_bool(
        "ui.discordSeen",
        "Discord offer seen",
        false,
        "Whether the introduction or the menu has offered to show Vigil on Discord.",
    );
    s.meta(i).group = String::new();
    let i = s.add_int(
        "ui.hintsSeen",
        "Hints seen",
        0,
        range(0.0, 255.0, 1.0, 0, ""),
        "The pages whose hint was seen, one bit each.",
    );
    s.meta(i).group = String::new();
    let i = s.add_choice(
        "ui.custom.base",
        "Start from",
        0,
        names(&THEMES),
        "The built-in theme your custom theme is based on.",
    );
    grp(s, i, "Theme editor", false);
    let i = s.add_float(
        "ui.custom.hue",
        "Accent hue",
        228.0,
        range(0.0, 360.0, 0.1, 1, "\u{B0}"),
        "Hue of the accent color, used for focus, selection and charts.",
    );
    grp(s, i, "Theme editor", false);
    let i = s.add_float(
        "ui.custom.saturation",
        "Accent saturation",
        1.0,
        range(0.0, 2.1, 0.001, 3, "x"),
        "How colorful the accent is. 0 is gray.",
    );
    grp(s, i, "Theme editor", false);
    let i = s.add_float(
        "ui.custom.brightness",
        "Accent brightness",
        1.0,
        range(0.0, 1.4, 0.001, 3, "x"),
        "How bright the accent is.",
    );
    grp(s, i, "Theme editor", false);
    let i = s.add_float(
        "ui.custom.tint",
        "Surface tint",
        0.3,
        range(0.0, 1.0, 0.05, 2, ""),
        "How much the surfaces lean toward a color.",
    );
    grp(s, i, "Theme editor", false);
    let i = s.add_float(
        "ui.custom.surfaceHue",
        "Surface hue",
        0.0,
        range(-180.0, 180.0, 5.0, 0, "\u{B0}"),
        "Which color that is, counted from the accent's hue: 0\u{B0} is the same, 180\u{B0} the opposite one.",
    );
    grp(s, i, "Theme editor", false);
    let i = s.add_float(
        "ui.custom.surfaceLight",
        "Surface brightness",
        0.0,
        range(-1.0, 1.0, 0.05, 2, ""),
        "Darker or lighter windows and cards than those of the theme you started from.",
    );
    grp(s, i, "Theme editor", false);
    let i = s.add_float(
        "ui.custom.contrast",
        "Contrast",
        1.0,
        range(0.8, 1.4, 0.05, 2, "x"),
        "Strength of borders and secondary text.",
    );
    grp(s, i, "Theme editor", false);
    let i = s.add_float(
        "ui.custom.radius",
        "Corner radius",
        1.0,
        range(0.5, 1.5, 0.05, 2, "x"),
        "Roundness of windows, cards and controls.",
    );
    grp(s, i, "Theme editor", false);
    let i = s.add_float(
        "ui.custom.glow",
        "Glow",
        0.5,
        range(0.0, 1.0, 0.05, 2, ""),
        "Soft light around accented elements.",
    );
    grp(s, i, "Theme editor", false);
    let i = s.add_float(
        "ui.custom.shadow",
        "Shadows",
        1.0,
        range(0.0, 2.0, 0.05, 2, "x"),
        "How strongly windows and cards stand out from what is behind them.",
    );
    grp(s, i, "Theme editor", false);
    let i = s.add_float(
        "ui.custom.dim",
        "Backdrop dim",
        1.0,
        range(0.0, 1.5, 0.05, 2, "x"),
        "How much the game behind Vigil is darkened, or brightened in a light theme.",
    );
    grp(s, i, "Theme editor", false);
    let i = s.add_bool(
        "data.replays",
        "Evidence replays",
        true,
        "Keeps the seconds around each piece of evidence, so that you can watch them again, from above or in 3D. Only while Vigil runs, in at most \
         32 MB of memory, and in the profiles that you save or that a past match keeps.",
    );
    grp(s, i, "Data", false);
    let i = s.add_float(
        "data.replayBefore",
        "Seconds before evidence",
        10.0,
        range(3.0, 30.0, 1.0, 0, " s"),
        "How much of what came before a piece of evidence its replay shows. Longer replays take more memory, so fewer of them are kept.",
    );
    grp(s, i, "Data", false);
    let i = s.add_float(
        "data.replayAfter",
        "Seconds after evidence",
        5.0,
        range(1.0, 30.0, 1.0, 0, " s"),
        "How much of what came after it. While more evidence follows, a replay goes on, for a minute at the most.",
    );
    grp(s, i, "Data", false);
    let i = s.add_bool(
        "data.matches",
        "Match history",
        true,
        "Remembers your last 500 matches: server, length, and who was detected. They stay on your computer.",
    );
    grp(s, i, "Data", false);
    register_utility_settings(s);
    register_identity_settings(s);
}

/// Some checks are in beta in every version, from 1.21.11 on all of them ([`vigil_detection::rules`]).
pub fn register_trial_setting(s: &mut Settings) {
    let i = s.add_bool(
        "alerts.trial",
        "Beta checks",
        false,
        "Checks marked \u{201c}Beta\u{201d} have limits that are not confirmed yet in this version of Minecraft. Off: they only collect \
         evidence. On: they alert and highlight as well; expect more false alarms.",
    );
    grp(s, i, "Alerts", false);
}

/// The addresses of the user's own servers (`game/servers.rs`).
pub const SMPS: &str = "servers.smp";
pub const PVP_SERVERS: &str = "servers.pvp";
/// The profiles that the user made, as `vigil_formats::servers` writes them.
pub const OWN_SERVERS: &str = "servers.own";

/// The mod's own: `start::waits_for_key` reads it before anything else of Vigil runs.
pub const WAITS: &str = "mod.waitsForKey";

/// Only for the Vigil mod, which starts with the game. (Vigil.exe asks before it connects.)
pub fn register_mod_settings(s: &mut Settings) {
    let i = s.add_bool(
        WAITS,
        "Wait for the key that opens Vigil",
        false,
        "Vigil leaves the game untouched until you press that key, for when other programs have to be in the game first. If your list of mods \
         has a button for Vigil, that starts it too. This counts from the next start of the game.",
    );
    grp(s, i, "Start", false);
    let i = s.add_bool(
        "mod.looksForUpdates",
        "Tell me about new versions",
        true,
        "Every few hours of play, asks GitHub for the newest version of Vigil. Settings \u{203a} About gets it for you. Nothing about you is \
         sent, and nothing is installed until you say so.",
    );
    grp(s, i, "Online", false);
    let i = s.add_bool(
        "mod.updatesItself",
        "Update by itself",
        false,
        "Gets a new version as soon as Vigil hears of it, outside matches. It starts with your next game, if it is signed by Vigil's owner. If the \
         game crashes with it twice in a row, the last version that worked starts again.",
    );
    grp(s, i, "Online", false);
    let i = s.add_bool(
        "mod.replacesFile",
        "Replace the file in mods, too",
        false,
        "Once a new version has worked for a whole game, it also takes the place of the mod's file when the game closes, so that your launcher \
         shows it. Leave this off in a modpack: some launchers put the old file back, or call the new one damaged.",
    );
    grp(s, i, "Online", false);
}

/// Only in a version whose servers fight in either way; in 1.8.9 there is one.
pub fn register_combat_setting(s: &mut Settings) {
    let i = s.add_choice(
        crate::combat_rules::SETTING,
        "Combat rules",
        0,
        names(&["Automatic", "1.8", "Modern"]),
        "How fights are judged. That depends on the server: with 1.8's rules every click hits fully, with modern ones each \
         attack is followed by a pause. Automatic finds out by itself; Status says what it found.",
    );
    grp(s, i, "Where checks run", false);
}

/// Only in a version in which all checks are in beta.
pub fn register_recorder_setting(s: &mut Settings) {
    let i = s.add_bool(
        crate::match_recorder::SETTING,
        "Record my matches",
        false,
        "Records each Hypixel match as \u{201c}Record this session\u{201d} in Status does. Such recordings show how honest players play, which the \
         beta checks need. They stay on your computer, in the folder traces, and hold player names and chat.",
    );
    grp(s, i, "Data", false);
    let i = s.add_float(
        crate::match_recorder::ROOM,
        "Room for recorded matches",
        crate::match_recorder::USUAL_ROOM,
        range(256.0, 20480.0, 256.0, 0, " MB"),
        "When all recorded matches together come near this, the oldest are deleted. Recordings that you started yourself stay.",
    );
    grp(s, i, "Data", false);
}

/// What Discord may show of the game (`game/presence.rs`). Nothing, until the player wants it.
fn register_discord_settings(s: &mut Settings) {
    let on = s.add_bool(
        presence::ON,
        "Show Vigil on Discord",
        false,
        "Your Discord profile shows that you play with Vigil, in which version of Minecraft and for how long, with a button to get Vigil. Whoever can see your activity there \
         can read it. It never has a player's name. This needs the Discord app on this computer. \
         If your launcher or another mod shows itself there too, turn that off: Discord may show only one.",
    );
    grp(s, on, "Discord", false);
    let below = |s: &mut Settings, i: usize| {
        let m = s.meta(i);
        m.group = "Discord".into();
        m.warning = "Vigil is not shown on Discord; this applies when it is.".into();
        m.warn_when = Some(Warn::new(move |reg, _| !reg.get(on).b()));
    };
    let i = s.add_bool(
        presence::GAME,
        "Server and game",
        true,
        "Adds where you play, such as \u{201c}Hypixel \u{b7} Bed Wars\u{201d}, and whether you are in a match. A server that Vigil does not know by \
         itself is only \u{201c}a server\u{201d}: its address and the name you gave it stay here.",
    );
    below(s, i);
    let i = s.add_bool(
        presence::NUMBERS,
        "Numbers of the match",
        false,
        "Adds how many players Vigil watches in your match, and how many of them it has flagged. Only the numbers.",
    );
    below(s, i);
}

/// `Runtime::registerSettings` (with `diagnostics::registerSettings`): `Runtime::initialize` declares it after
/// the engine's and before the interface's.
pub fn register_runtime_settings(s: &mut Settings) {
    let i = s.add_bool(
        "alerts.chat",
        "Chat alerts",
        true,
        "Print a line in chat when a detection fires. Hover it to read the evidence.",
    );
    grp(s, i, "Alerts", false);
    let i = s.add_bool(
        "alerts.clickReport",
        "Click to report",
        true,
        "Clicking a chat alert reports that player with the server's command: /wdr on Hypixel, /report elsewhere, or what the server's \
         profile says. When off, clicking opens the player in Vigil.",
    );
    grp(s, i, "Alerts", false);
    let i = s.add_bool("alerts.sound", "Alert sound", true, "Play a soft chime when a detection fires.");
    grp(s, i, "Alerts", false);
    let i = s.add_bool(
        "alerts.toast",
        "On-screen notifications",
        true,
        "Show a notification card when a detection fires. Pressing the menu key while it is visible opens that player.",
    );
    grp(s, i, "Alerts", false);
    let i = s.add_float(
        crate::match_recorder::MINUTES,
        "Longest recording",
        crate::match_recorder::USUAL_MINUTES,
        range(10.0, 720.0, 10.0, 0, " min"),
        "A recording stops by itself after this time, or at the size below, so that a forgotten one does not fill the disk.",
    );
    grp(s, i, "Data", false);
    let i = s.add_float(
        crate::match_recorder::SIZE,
        "Largest recording",
        crate::match_recorder::USUAL_SIZE,
        range(64.0, 8192.0, 64.0, 0, " MB"),
        "How large the file of one recording may become. One minute takes about 1 to 2 MB; the copy to send is much smaller.",
    );
    grp(s, i, "Data", false);
    let h = "Suspect Highlight";
    let i = s.add_bool(
        "highlight.enabled",
        "Suspect Highlight",
        true,
        "Outline players whose suspicion is above the threshold, in the same colors as their halo. Drawn by Vigil; \
         nametags, teams and the player list are never changed.",
    );
    grp(s, i, h, false);
    let i = s.add_float(
        "highlight.threshold",
        "Highlight threshold",
        50.0,
        range(10.0, 100.0, 1.0, 0, "%"),
        "Overall suspicion at which a player is outlined.",
    );
    grp(s, i, h, false);
    let i = s.add_bool(
        "highlight.confirmed",
        "Highlight confirmed players",
        true,
        "Outline players you confirmed, in your verdict color, whatever Vigil's confidence.",
    );
    grp(s, i, h, false);
    let i = s.add_bool(
        "highlight.markers",
        "Over-head markers",
        true,
        "A small marker above highlighted players: the confidence ring and a shape for the tier (\u{25C7} elevated, \
         \u{25C6} high, \u{25B2} critical) or your verdict.",
    );
    grp(s, i, h, false);
    let i = s.add_int(
        "highlight.thickness",
        "Outline width",
        2,
        range(1.0, 6.0, 1.0, 0, "px"),
        "Line width of the outline.",
    );
    grp(s, i, h, false);
    let i = s.add_bool("highlight.fill", "Tinted volume", true, "Fill the outlined box with a faint tint.");
    grp(s, i, h, false);
    let i = s.add_bool(
        "general.anyServer",
        "Run outside Hypixel",
        false,
        if crate::names::is_modern() {
            "Observe on other servers too. There Vigil cannot know what is a match: the checks begin with the first hit between two players, and \
             end when you change the world or the server."
        } else {
            "Allow Vigil to observe on servers other than hypixel.net. Game-context detection is tuned for Hypixel's \
             scoreboards."
        },
    );
    grp(s, i, "Where checks run", true);
    let m = s.meta(i);
    m.warning = "Other servers use different scoreboards and mechanics; contexts may be misread.".into();
    m.warn_when = Some(Warn::new(|reg, i| reg.get(i).b()));
    const TYPED: &str = "Several addresses with commas between them; example.net also stands for play.example.net.";
    let i = s.add_text(
        SMPS,
        "SMP servers",
        b"",
        &format!("Vigil observes here too, from the moment you join: an SMP has no lobbies and no matches. {TYPED}"),
    );
    grp(s, i, "Your servers", false);
    let i = s.add_text(
        PVP_SERVERS,
        "PvP servers",
        b"",
        &format!("Vigil observes here too. The checks begin with the first hit between two players. {TYPED}"),
    );
    grp(s, i, "Your servers", false);
    let i = s.add_text(
        OWN_SERVERS,
        "Your server profiles",
        b"",
        "Servers with a name of their own: whether it is an SMP or a server for PvP, how people fight there, and its addresses.",
    );
    grp(s, i, "Your servers", false);
    let i = s.add_bool(
        "general.compatibility",
        "Look up what Vigil works with",
        true,
        "Once a day, gets the newest list of the games and clients Vigil was tried in from its project on GitHub. Status shows what it \
         says about yours. Nothing about you is sent. Without it, Vigil shows the list it came with.",
    );
    grp(s, i, "Online", false);
    register_discord_settings(s);
    s.add_bool(
        "diagnostics.recordTape",
        "Record the runtime tape",
        false,
        "Record the runtime's boundary to the tapes folder (at most 10 minutes or 256 MB; contains names and chat). \
         Read at start.",
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::SettingType;
    use vigil_formats::json::format_g;

    /// Every setting's declaration, in registry order.
    fn dump(s: &Settings) -> Vec<u8> {
        let num = |v: f64| format_g(v, 17);
        let mut o = String::new();
        for (i, st) in s.all().iter().enumerate() {
            let kind = match st.kind {
                SettingType::Bool => 0,
                SettingType::Int => 1,
                SettingType::Float => 2,
                SettingType::Choice => 3,
                SettingType::Key => 4,
                SettingType::Text => 5,
            };
            o += &format!(
                "{}\ttype={kind}\tlabel={}\tgroup={}\tadvanced={}\tdeferred={}\tdef={}\ttextDef={}\trange={},{},{},{},{}\t\
                 choices={}\twarnWhen={}\twarningAtDefault={}\n\ttooltip={}\n\twarning={}\n",
                st.key,
                st.label,
                st.group,
                u8::from(st.advanced),
                u8::from(st.deferred),
                num(st.def),
                String::from_utf8_lossy(&st.text_def),
                num(st.range.min),
                num(st.range.max),
                num(st.range.step),
                st.range.decimals,
                st.range.unit,
                st.choices.join("|"),
                u8::from(st.warn_when.is_some()),
                u8::from(s.warning_active(i)),
                st.tooltip,
                st.warning,
            );
        }
        o.into_bytes()
    }

    /// A changed declaration changes the settings file and the Settings page. After an intended change, look at the
    /// difference that `VIGIL_RECORD=1 cargo test -p vigil-runtime --lib declarations` writes.
    #[test]
    fn declarations_are_the_committed_ones() {
        let _serial = crate::log::TEST_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut s = Settings::new(b"test");
        register_engine_settings(&mut s, &engine_declaration(Game::V1_8_9));
        let before = s.all().len();
        register_runtime_settings(&mut s);
        assert_eq!(s.all().len(), before + 21);
        register_interface_settings(&mut s);
        let path =
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tests/fixtures/ui-reference/settings-declarations.txt");
        let got = dump(&s);
        if std::env::var_os("VIGIL_RECORD").is_some() {
            std::fs::write(path, &got).unwrap();
        }
        let expect = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        let got = String::from_utf8(got).unwrap();
        for (n, (a, b)) in expect.lines().zip(got.lines()).enumerate() {
            assert_eq!(a, b, "line {}", n + 1);
        }
        assert_eq!(expect.lines().count(), got.lines().count());

        // Registering them again adds nothing.
        let all = s.all().len();
        register_runtime_settings(&mut s);
        assert_eq!(s.all().len(), all);
        let any = s.index("general.anyServer").unwrap();
        assert!(!s.warning_active(any));
        s.set(any, 1.0);
        assert!(s.warning_active(any));
    }

    #[test]
    fn fast_buy_is_only_for_1_8_9() {
        use crate::names::{Naming, set};
        let _serial = crate::log::TEST_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        for (naming, there) in [(Naming::Fabric12111, false), (Naming::Mojang2612, false), (Naming::Readable, true)] {
            set(naming);
            let mut s = Settings::new(b"test");
            register_interface_settings(&mut s);
            for key in ["utilities.fastBuy", "utilities.fastBuy.key"] {
                assert_eq!(s.index(key).is_some(), there, "{naming:?}: {key}");
            }
            assert!(s.index("utilities.autoWho").is_some());
        }
    }
}
