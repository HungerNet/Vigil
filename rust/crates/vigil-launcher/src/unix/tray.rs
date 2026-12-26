//! The icon beside the clock on Linux: what desktops know as a "status notifier item" (KDE, Cinnamon, Xfce, and GNOME with its extension), with its
//! menu ("dbusmenu") and the desktop's notifications, all over the message bus. Where a desktop shows no such icons there is none; the
//! waiting Vigil works all the same, and its entry among the applications does what the menu does (`install`).

#[path = "dbus.rs"]
mod dbus;

use crate::picture;
use dbus::{Bus, CALL, ERROR, Message, SIGNAL, Value, named, text};
use std::cell::RefCell;
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

/// A line of the menu; `id` 0 cannot be chosen, an empty text is a separator.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Item {
    pub id: u32,
    pub text: String,
    pub checked: bool,
}

/// What the icon asks its program.
pub trait Owner {
    /// Every `run`'s interval.
    fn tick(&mut self, icon: &TrayIcon);
    fn menu(&mut self) -> Vec<Item>;
    fn chosen(&mut self, id: u32, icon: &TrayIcon);
    /// The icon itself was clicked, or a notification.
    fn clicked(&mut self, notification: bool);
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Wish {
    Tip(String),
    Note(String, String),
    Close,
}

/// What the program wishes of its icon. It is done when the program's turn is over.
#[derive(Debug, Default)]
pub struct TrayIcon(RefCell<Vec<Wish>>);

impl TrayIcon {
    fn wish(&self, w: Wish) {
        self.0.borrow_mut().push(w);
    }
    /// The text beside the mouse.
    pub fn set_tip(&self, text: &str) {
        self.wish(Wish::Tip(text.to_string()));
    }
    /// The desktop's own notification; it decides whether to show it.
    pub fn notify(&self, title: &str, text: &str) {
        self.wish(Wish::Note(title.to_string(), text.to_string()));
    }
    /// Ends `run`.
    pub fn close(&self) {
        self.wish(Wish::Close);
    }
}

const ITEM: &str = "org.kde.StatusNotifierItem";
const ITEM_PATH: &str = "/StatusNotifierItem";
const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const MENU: &str = "com.canonical.dbusmenu";
const MENU_PATH: &str = "/MenuBar";
const NOTES: &str = "org.freedesktop.Notifications";
const NOTES_PATH: &str = "/org/freedesktop/Notifications";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

struct Icon {
    bus: Bus,
    owner: Box<dyn Owner>,
    wishes: TrayIcon,
    name: String,
    tip: String,
    pictures: Value,
    menu: Vec<Item>,
    revision: u32,
    /// Our notifications that may still be clicked, and the calls that will say their numbers.
    notes: Vec<u32>,
    asked: Vec<u32>,
}

/// The icon in the sizes that panels have: width, height, and the pixels with their transparency first.
fn pictures() -> Value {
    let one = |size: usize| {
        let pixels = picture::icon(size);
        let bytes = pixels.chunks_exact(4).flat_map(|p| [p[3], p[0], p[1], p[2]]).map(Value::Byte).collect();
        Value::Struct(vec![Value::Int(size as i32), Value::Int(size as i32), Value::List("y".into(), bytes)])
    };
    Value::List("(iiay)".into(), [22, 32, 48].map(one).into())
}

/// A line's properties, as dbusmenu has them.
fn properties(item: &Item) -> Value {
    if item.text.is_empty() {
        return named(vec![("type", text("separator"))]);
    }
    // (An underscore marks the letter that chooses the line.)
    let mut all = vec![("label", text(item.text.replace('_', "__"))), ("enabled", Value::Bool(item.id != 0))];
    if item.checked {
        all.push(("toggle-type", text("checkmark")));
        all.push(("toggle-state", Value::Int(1)));
    }
    named(all)
}

/// The lines' numbers on the bus are their places, from 1; 0 is the menu itself.
fn layout(menu: &[Item]) -> Value {
    let line = |(i, item): (usize, &Item)| {
        let children = Value::List("v".into(), Vec::new());
        Value::Any(Box::new(Value::Struct(vec![Value::Int(i as i32 + 1), properties(item), children])))
    };
    let root = named(vec![("children-display", text("submenu"))]);
    Value::Struct(vec![Value::Int(0), root, Value::List("v".into(), menu.iter().enumerate().map(line).collect())])
}

/// Notifications may have marks in them; this is plain text.
fn plain(t: &str) -> String {
    t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

impl Icon {
    /// Shows it to whom shows such icons. Nobody there: nothing happens, until one comes.
    fn register(&mut self) {
        let name = text(&self.name);
        self.bus.send(Message::call(
            WATCHER,
            "/StatusNotifierWatcher",
            WATCHER,
            "RegisterStatusNotifierItem",
            vec![name],
        ));
    }

    fn start(&mut self) {
        self.bus.ask("RequestName", vec![text(&self.name), Value::Uint(4)]);
        for rule in [
            format!("type='signal',sender='org.freedesktop.DBus',member='NameOwnerChanged',arg0='{WATCHER}'"),
            format!("type='signal',interface='{NOTES}'"),
        ] {
            self.bus.ask("AddMatch", vec![text(rule)]);
        }
        self.register();
    }

    /// Does what the program wished. False: it is to end.
    fn fulfil(&mut self) -> bool {
        let wishes = std::mem::take(&mut *self.wishes.0.borrow_mut());
        for wish in wishes {
            match wish {
                Wish::Close => return false,
                Wish::Tip(tip) => {
                    self.tip = tip;
                    self.bus.send(Message::signal(ITEM_PATH, ITEM, "NewToolTip", vec![]));
                }
                Wish::Note(title, body) => {
                    let actions = ["default", "Open"].map(text).to_vec();
                    let hints = named(vec![("desktop-entry", text("vigil"))]);
                    let body = vec![
                        text("Vigil"),
                        Value::Uint(0),
                        text(picture_file()),
                        text(title),
                        text(plain(&body)),
                        Value::List("s".into(), actions),
                        hints,
                        Value::Int(-1),
                    ];
                    self.asked.push(self.bus.send(Message::call(NOTES, NOTES_PATH, NOTES, "Notify", body)));
                }
            }
        }
        true
    }

    /// Asks the program for its menu, and says so when it is another one than before.
    fn look_at_the_menu(&mut self) -> bool {
        let menu = self.owner.menu();
        let changed = menu != self.menu;
        if changed {
            self.menu = menu;
            self.revision += 1;
            let body = vec![Value::Uint(self.revision), Value::Int(0)];
            self.bus.send(Message::signal(MENU_PATH, MENU, "LayoutUpdated", body));
        }
        changed
    }

    fn property(&self, path: &str, name: &str) -> Option<Value> {
        let none = || Value::List("(iiay)".into(), Vec::new());
        Some(match (path, name) {
            (MENU_PATH, "Version") => Value::Uint(3),
            (MENU_PATH, "Status") => text("normal"),
            (MENU_PATH, "TextDirection") => text("ltr"),
            (MENU_PATH, "IconThemePath") => Value::List("s".into(), Vec::new()),
            (ITEM_PATH, "Category") => text("ApplicationStatus"),
            (ITEM_PATH, "Id") => text("vigil"),
            (ITEM_PATH, "Title") => text("Vigil"),
            (ITEM_PATH, "Status") => text("Active"),
            (ITEM_PATH, "WindowId") => Value::Int(0),
            (
                ITEM_PATH,
                "IconName" | "IconThemePath" | "OverlayIconName" | "AttentionIconName" | "AttentionMovieName",
            ) => text(""),
            (ITEM_PATH, "IconPixmap") => self.pictures.clone(),
            (ITEM_PATH, "OverlayIconPixmap" | "AttentionIconPixmap") => none(),
            (ITEM_PATH, "ToolTip") => {
                let (title, rest) = self.tip.split_once('\n').unwrap_or((&self.tip, ""));
                Value::Struct(vec![text(""), none(), text(title), text(plain(rest))])
            }
            (ITEM_PATH, "ItemIsMenu") => Value::Bool(false),
            (ITEM_PATH, "Menu") => Value::Path(MENU_PATH.into()),
            _ => return None,
        })
    }

    fn all_properties(&self, path: &str) -> Value {
        const NAMES: [&str; 18] = [
            "Version",
            "Status",
            "TextDirection",
            "IconThemePath",
            "Category",
            "Id",
            "Title",
            "WindowId",
            "IconName",
            "OverlayIconName",
            "AttentionIconName",
            "AttentionMovieName",
            "IconPixmap",
            "OverlayIconPixmap",
            "AttentionIconPixmap",
            "ToolTip",
            "ItemIsMenu",
            "Menu",
        ];
        named(NAMES.into_iter().filter_map(|n| Some((n, self.property(path, n)?))).collect())
    }

    /// The program is told that a line of the menu was clicked.
    fn choose(&mut self, line: i32) {
        let chosen = usize::try_from(line - 1).ok().and_then(|i| self.menu.get(i)).map(|item| item.id);
        if let Some(id) = chosen.filter(|id| *id != 0) {
            self.owner.chosen(id, &self.wishes);
        }
    }

    /// A call of the desktop. None: Vigil does not have this.
    fn called(&mut self, m: &Message) -> Option<Vec<Value>> {
        let arg = |i: usize| m.body.get(i);
        let int = |i: usize| arg(i).map_or(0, Value::as_int);
        Some(match (m.path.as_str(), m.member.as_str()) {
            (path, "Get") if m.interface == PROPERTIES => {
                vec![Value::Any(Box::new(self.property(path, arg(1)?.as_text())?))]
            }
            (path @ (ITEM_PATH | MENU_PATH), "GetAll") => vec![self.all_properties(path)],
            (path, "Introspect") => vec![text(described(path))],
            (_, "Ping") => vec![],
            (ITEM_PATH, "Activate") => {
                self.owner.clicked(false);
                vec![]
            }
            (ITEM_PATH, "SecondaryActivate" | "ContextMenu" | "Scroll" | "ProvideXdgActivationToken") => vec![],
            (MENU_PATH, "GetLayout") => {
                self.look_at_the_menu();
                let line = usize::try_from(int(0)).ok()?;
                let of = match line {
                    0 => layout(&self.menu),
                    n => {
                        let children = Value::List("v".into(), Vec::new());
                        Value::Struct(vec![Value::Int(int(0)), properties(self.menu.get(n - 1)?), children])
                    }
                };
                vec![Value::Uint(self.revision), of]
            }
            (MENU_PATH, "GetGroupProperties") => {
                let ids: Vec<i32> = arg(0)?.items().iter().map(Value::as_int).collect();
                let wanted = self.menu.iter().zip(1..).filter(|(_, n)| ids.is_empty() || ids.contains(n));
                let all = wanted.map(|(item, n)| Value::Struct(vec![Value::Int(n), properties(item)])).collect();
                vec![Value::List("(ia{sv})".into(), all)]
            }
            (MENU_PATH, "GetProperty") => {
                let item = self.menu.get(usize::try_from(int(0) - 1).ok()?)?;
                let all = properties(item);
                let named =
                    |p: &Value| matches!(p, Value::Pair(n, _) if n.as_text() == arg(1).map_or("", Value::as_text));
                let Value::Pair(_, v) = all.items().iter().find(|p| named(p))?.clone() else { return None };
                vec![*v]
            }
            (MENU_PATH, "AboutToShow") => vec![Value::Bool(self.look_at_the_menu())],
            (MENU_PATH, "AboutToShowGroup") => {
                let changed = if self.look_at_the_menu() { vec![Value::Int(0)] } else { Vec::new() };
                vec![Value::List("i".into(), changed), Value::List("i".into(), Vec::new())]
            }
            (MENU_PATH, "Event") => {
                if arg(1)?.as_text() == "clicked" {
                    self.choose(int(0));
                }
                vec![]
            }
            (MENU_PATH, "EventGroup") => {
                let clicked = |e: &&Value| e.items().get(1).is_some_and(|k| k.as_text() == "clicked");
                let lines: Vec<i32> = arg(0)?.items().iter().filter(clicked).map(|e| e.items()[0].as_int()).collect();
                lines.into_iter().for_each(|line| self.choose(line));
                vec![Value::List("i".into(), Vec::new())]
            }
            _ => return None,
        })
    }

    fn heard(&mut self, m: &Message) {
        let arg = |i: usize| m.body.get(i);
        match (m.kind, m.member.as_str()) {
            (CALL, _) => {
                let answer = self.called(m).map_or_else(|| m.not_known(), |body| m.answer(body));
                self.bus.send(answer);
            }
            // Somebody who shows such icons has come, or begins again.
            (SIGNAL, "NameOwnerChanged") if arg(2).is_some_and(|new| !new.as_text().is_empty()) => self.register(),
            (SIGNAL, "ActionInvoked") if arg(0).is_some_and(|n| self.notes.contains(&(n.as_int() as u32))) => {
                self.owner.clicked(true);
            }
            (SIGNAL, "NotificationClosed") => {
                let which = arg(0).map_or(0, Value::as_int) as u32;
                self.notes.retain(|n| *n != which);
            }
            (SIGNAL, _) => {}
            _ => {
                if let Some(i) = self.asked.iter().position(|n| *n == m.answers) {
                    self.asked.swap_remove(i);
                    if m.kind != ERROR {
                        self.notes.push(arg(0).map_or(0, Value::as_int) as u32);
                    }
                }
            }
        }
    }
}

/// The installed icon's file; empty when Vigil is not installed.
fn picture_file() -> String {
    let file = crate::install::Places::product().map(|p| p.program.join("vigil.png")).filter(|f| f.is_file());
    file.map(|f| f.display().to_string()).unwrap_or_default()
}

/// What there is at a path, for those who ask before they call.
fn described(path: &str) -> String {
    let what = match path {
        ITEM_PATH => format!(
            "<interface name=\"{ITEM}\"><method name=\"Activate\"><arg type=\"i\" direction=\"in\"/><arg type=\"i\" direction=\"in\"/></method>\
             <property name=\"Category\" type=\"s\" access=\"read\"/><property name=\"Id\" type=\"s\" access=\"read\"/>\
             <property name=\"Title\" type=\"s\" access=\"read\"/><property name=\"Status\" type=\"s\" access=\"read\"/>\
             <property name=\"IconName\" type=\"s\" access=\"read\"/><property name=\"IconPixmap\" type=\"a(iiay)\" access=\"read\"/>\
             <property name=\"ToolTip\" type=\"(sa(iiay)ss)\" access=\"read\"/><property name=\"ItemIsMenu\" type=\"b\" access=\"read\"/>\
             <property name=\"Menu\" type=\"o\" access=\"read\"/><signal name=\"NewToolTip\"/></interface>"
        ),
        MENU_PATH => {
            format!("<interface name=\"{MENU}\"><property name=\"Version\" type=\"u\" access=\"read\"/></interface>")
        }
        _ => "<node name=\"StatusNotifierItem\"/><node name=\"MenuBar\"/>".to_string(),
    };
    format!("<node>{what}</node>")
}

/// Shows the icon and runs until `TrayIcon::close`. `tick` is called every `interval` milliseconds, first at once.
pub fn run(owner: Box<dyn Owner>, interval: u32) {
    let interval = Duration::from_millis(interval.into());
    let Some(bus) = Bus::open() else {
        crate::logfile::launcher("no message bus: no icon and no notifications");
        return without(owner, interval);
    };
    let mut icon = Icon {
        bus,
        owner,
        wishes: TrayIcon::default(),
        name: format!("{ITEM}-{}-1", std::process::id()),
        tip: "Vigil".to_string(),
        pictures: pictures(),
        menu: Vec::new(),
        revision: 1,
        notes: Vec::new(),
        asked: Vec::new(),
    };
    icon.start();
    let mut next = Instant::now();
    loop {
        match icon.bus.from.recv_timeout(next.saturating_duration_since(Instant::now())) {
            Ok(message) => icon.heard(&message),
            Err(RecvTimeoutError::Timeout) => {
                icon.owner.tick(&icon.wishes);
                icon.look_at_the_menu();
                next = Instant::now() + interval;
            }
            Err(RecvTimeoutError::Disconnected) => return, // The user has logged out.
        }
        if !icon.fulfil() {
            return;
        }
    }
}

/// The same without anything to be seen.
fn without(mut owner: Box<dyn Owner>, interval: Duration) {
    let icon = TrayIcon::default();
    while !icon.0.take().contains(&Wish::Close) {
        owner.tick(&icon);
        if !icon.0.borrow().contains(&Wish::Close) {
            std::thread::sleep(interval);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_as_the_desktop_reads_it() {
        let menu = [
            Item { id: 0, text: "Waiting".into(), checked: false },
            Item::default(),
            Item { id: 7, text: "Ask_first".into(), checked: true },
        ];
        let layout = layout(&menu);
        let [Value::Int(0), _, Value::List(_, lines)] = layout.items() else { panic!("{layout:?}") };
        assert_eq!(lines.len(), 3);
        let has = |i: usize, name: &str, v: Value| {
            let is = |p: &Value| matches!(p, Value::Pair(n, w) if n.as_text() == name && **w == Value::Any(Box::new(v.clone())));
            properties(&menu[i]).items().iter().any(is)
        };
        assert!(has(0, "enabled", Value::Bool(false)) && has(1, "type", text("separator")));
        assert!(has(2, "label", text("Ask__first")) && has(2, "toggle-state", Value::Int(1)));
        assert_eq!(plain("a <b> & c"), "a &lt;b&gt; &amp; c");
    }
}
