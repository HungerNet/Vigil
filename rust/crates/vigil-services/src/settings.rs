//! The settings the services declare (`utilities::registerSettings`, `identity::registerSettings`),
//! as data. The C++ settings registry stays the source of truth at run time (RUST_PLAN.md §4: the
//! core layer is ported later); this declaration is proven equal to what the registry holds after
//! registration by `tests/fixtures/services/settings.json` (written by `VigilServices --fixtures`).

use vigil_formats::json::{self, Value};

/// `SettingType` (the kinds the services use).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingKind {
    Bool,
    Int,
    Key,
    Text,
}

/// One declared setting, as the registry holds it after `add*` (ranges normalized as `addInt` does).
#[derive(Clone, Debug, PartialEq)]
pub struct SettingDecl {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: SettingKind,
    /// Bool (0/1), Int, Key (virtual-key code).
    pub def: f64,
    /// Text.
    pub text_def: &'static str,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub decimals: i32,
    pub unit: &'static str,
    pub tooltip: &'static str,
    pub group: &'static str,
    pub advanced: bool,
}

const fn base(key: &'static str, label: &'static str, kind: SettingKind, tooltip: &'static str) -> SettingDecl {
    SettingDecl {
        key,
        label,
        kind,
        def: 0.0,
        text_def: "",
        min: 0.0,
        max: 1.0,
        step: 0.0,
        decimals: 2,
        unit: "",
        tooltip,
        group: "",
        advanced: false,
    }
}

fn boolean(key: &'static str, label: &'static str, def: bool, tooltip: &'static str) -> SettingDecl {
    SettingDecl { def: if def { 1.0 } else { 0.0 }, ..base(key, label, SettingKind::Bool, tooltip) }
}

fn key(key: &'static str, label: &'static str, def: i32, tooltip: &'static str) -> SettingDecl {
    SettingDecl { def: f64::from(def), ..base(key, label, SettingKind::Key, tooltip) }
}

fn grouped(mut s: SettingDecl, group: &'static str, advanced: bool) -> SettingDecl {
    s.group = group;
    s.advanced = advanced;
    s
}

/// `utilities::registerSettings`, in registration order.
pub fn utilities() -> Vec<SettingDecl> {
    let g = |s, adv| grouped(s, "Utilities", adv);
    vec![
        g(
            boolean(
                "utilities.autoWho",
                "Auto Who",
                false,
                "Sends /who as soon as a game starts so you see everyone in the lobby.",
            ),
            false,
        ),
        g(
            SettingDecl {
                def: 400.0,
                min: 0.0,
                max: 3000.0,
                step: 50.0,
                decimals: 0,
                unit: "ms",
                ..base(
                    "utilities.autoWho.delay",
                    "Delay",
                    SettingKind::Int,
                    "Wait this long after the game-start message before sending /who.",
                )
            },
            true,
        ),
        g(key("utilities.autoWho.key", "Toggle Auto Who", 0, "Keyboard shortcut that turns Auto Who on or off."), true),
        g(
            boolean(
                "utilities.fastBuy",
                "Fast Buy",
                false,
                "In the Bed Wars Quick Buy menu, a left click buys instantly (it is sent as the shop's middle-click purchase).",
            ),
            false,
        ),
        g(key("utilities.fastBuy.key", "Toggle Fast Buy", 0, "Keyboard shortcut that turns Fast Buy on or off."), true),
        g(
            boolean(
                "utilities.partyChat",
                "Party Detector",
                false,
                "In Bed Wars pre-game lobbies, groups the \"has joined\" and \"has quit\" lines that arrive together and reports the party size.",
            ),
            false,
        ),
        g(
            key(
                "utilities.partyChat.key",
                "Toggle Party Detector",
                0,
                "Keyboard shortcut that turns the Party Detector on or off.",
            ),
            true,
        ),
        g(
            boolean(
                "utilities.partyQueue",
                "Party Queue Detector",
                false,
                "When you join a Bed Wars queue on a busy server, finds parties from players that were spawned with consecutive entity ids.",
            ),
            false,
        ),
        g(
            key(
                "utilities.partyQueue.key",
                "Toggle Party Queue Detector",
                0,
                "Keyboard shortcut that turns the Party Queue Detector on or off.",
            ),
            true,
        ),
        g(
            boolean(
                "utilities.announce",
                "Announce in chat",
                true,
                "Print utility results (parties found, /who sent) as a Vigil chat line. Results always appear on the Utilities page.",
            ),
            false,
        ),
    ]
}

/// `identity::registerSettings`, in registration order.
pub fn identity() -> Vec<SettingDecl> {
    let g = |s, adv| grouped(s, "Identity", adv);
    vec![
        g(
            boolean(
                "identity.skinDenick",
                "Skin denicker",
                true,
                "Recognises nicked players and identifies the account that owns their skin. Looking up an owner contacts Mojang's public profile service.",
            ),
            false,
        ),
        g(
            boolean(
                "identity.autoLookup",
                "Look up automatically",
                true,
                "Look up skin owners as soon as a nicked player is seen. When off, lookups happen only when you ask for one in a player's Identity tab.",
            ),
            false,
        ),
        g(
            boolean(
                "identity.numberDenick",
                "Number denicker",
                false,
                "Uses the lifetime counters Bed Wars announces (\"final #23,835\", \"bed #21,362\") to find candidate accounts for nicked players. Requires your own Bordic API key.",
            ),
            false,
        ),
        g(
            SettingDecl {
                text_def: "",
                ..base(
                    "identity.bordicKey",
                    "Bordic API key",
                    SettingKind::Text,
                    "Your personal key for the number denicker. Stored only in Vigil's configuration file and sent only to Bordic.",
                )
            },
            false,
        ),
        g(
            boolean(
                "identity.announce",
                "Announce in chat",
                true,
                "Print a Vigil chat line when a nicked player is identified.",
            ),
            true,
        ),
    ]
}

/// The fixture document: `{"kind":"vigil-services-settings","format":1,"settings":[…]}` (indent 2),
/// the same bytes `VigilServices --fixtures` writes from the registry.
pub fn document() -> Vec<u8> {
    let mut list = Value::array();
    for s in utilities().into_iter().chain(identity()) {
        let mut o = Value::object();
        o.set("key", Value::str(s.key));
        o.set("label", Value::str(s.label));
        let kind = match s.kind {
            SettingKind::Bool => "bool",
            SettingKind::Int => "int",
            SettingKind::Key => "key",
            SettingKind::Text => "text",
        };
        o.set("type", Value::str(kind));
        if s.kind == SettingKind::Text {
            o.set("default", Value::str(s.text_def));
        } else {
            o.set("default", Value::num(s.def));
        }
        o.set("min", Value::num(s.min));
        o.set("max", Value::num(s.max));
        o.set("step", Value::num(s.step));
        o.set("decimals", Value::num(s.decimals));
        o.set("unit", Value::str(s.unit));
        o.set("tooltip", Value::str(s.tooltip));
        o.set("group", Value::str(s.group));
        o.set("advanced", Value::Bool(s.advanced));
        list.push(o);
    }
    let mut root = Value::object();
    root.set("kind", Value::str("vigil-services-settings"));
    root.set("format", Value::num(1));
    root.set("settings", list);
    let mut out = json::write(&root, 2);
    out.push(b'\n');
    out
}
