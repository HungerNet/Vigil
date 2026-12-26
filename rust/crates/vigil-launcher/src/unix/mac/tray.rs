//! The icon in the menu bar of a Mac, with its menu, and the notifications.

use super::objc::{
    Id, Image, Point, Pool, Told, application, ask_for_notes, class, listener, next_event, send, string, text_of, told,
};
use crate::picture;
use std::cell::RefCell;
use std::ffi::OsStr;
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

/// The icon of the running program.
#[derive(Debug)]
pub struct TrayIcon {
    item: Id,
    /// Who shows notifications; null when this program is not in an application's folder, as macOS wants it.
    center: Id,
    /// Whether it may.
    may: RefCell<bool>,
    ends: RefCell<bool>,
}

impl TrayIcon {
    /// The text beside the mouse.
    pub fn set_tip(&self, text: &str) {
        let button = send!(self.item, "button" => Id);
        send!(button, "setToolTip:", Id = string(text) => ());
    }

    /// macOS decides whether to show it. If this application may not, a program of the system's shows it instead.
    pub fn notify(&self, title: &str, text: &str) {
        if !*self.may.borrow() {
            let says = "on run argv\ndisplay notification (item 2 of argv) with title (item 1 of argv)\nend run";
            super::start("/usr/bin/osascript", &["-e", says, title, text].map(OsStr::new));
            return;
        }
        let note = send!(class("UNMutableNotificationContent"), "new" => Id);
        send!(note, "setTitle:", Id = string(title) => ());
        send!(note, "setBody:", Id = string(text) => ());
        let name = string(&format!("vigil-{}", Instant::now().elapsed().as_nanos() + u128::from(crate::update::now())));
        let nothing: Id = std::ptr::null_mut();
        let request = send!(class("UNNotificationRequest"), "requestWithIdentifier:content:trigger:",
            Id = name, Id = note, Id = nothing => Id);
        send!(self.center, "addNotificationRequest:withCompletionHandler:", Id = request, Id = nothing => ());
        send!(note, "release" => ());
    }

    /// Ends `run`.
    pub fn close(&self) {
        *self.ends.borrow_mut() = true;
    }

    fn show_menu(&self, lines: &[Item], listener: Id) {
        let nothing = string("");
        let menu = send!(class("NSMenu"), "new" => Id);
        send!(menu, "setAutoenablesItems:", bool = false => ());
        for line in lines {
            if line.text.is_empty() {
                let separator = send!(class("NSMenuItem"), "separatorItem" => Id);
                send!(menu, "addItem:", Id = separator => ());
                continue;
            }
            let action = super::objc::selector("chosen:");
            let item = send!(menu, "addItemWithTitle:action:keyEquivalent:",
                Id = string(&line.text), super::objc::Sel = action, Id = nothing => Id);
            send!(item, "setTarget:", Id = listener => ());
            send!(item, "setTag:", isize = line.id as isize => ());
            send!(item, "setEnabled:", bool = line.id != 0 => ());
            send!(item, "setState:", isize = line.checked.into() => ());
        }
        send!(self.item, "setMenu:", Id = menu => ());
        send!(menu, "release" => ());
    }
}

/// The mark alone, black: macOS gives it the menu bar's colour.
fn mark() -> Id {
    const POINTS: usize = 18;
    let image = Image::new(&picture::mark(POINTS * 2), (POINTS * 2, POINTS * 2), true);
    let size = Point { x: POINTS as f64, y: POINTS as f64 };
    let picture = send!(class("NSImage"), "alloc" => Id);
    let picture = send!(picture, "initWithCGImage:size:", Id = image.0, Point = size => Id);
    send!(picture, "setTemplate:", bool = true => ());
    picture
}

/// Shows the icon and runs until `TrayIcon::close`. `tick` is called every `interval` milliseconds, first at once.
pub fn run(mut owner: Box<dyn Owner>, interval: u32) {
    let interval = Duration::from_millis(interval.into());
    let pool = Pool::new();
    let app = application(false);
    let listener = listener();
    send!(app, "setDelegate:", Id = listener => ());
    send!(app, "finishLaunching" => ());
    let bar = send!(class("NSStatusBar"), "systemStatusBar" => Id);
    // (-2: as wide as high. It is kept for as long as this program runs.)
    let item = send!(bar, "statusItemWithLength:", f64 = -2.0 => Id);
    send!(item, "retain" => Id);
    let button = send!(item, "button" => Id);
    send!(button, "setImage:", Id = mark() => ());
    send!(button, "setAccessibilityLabel:", Id = string("Vigil") => ());
    let bundle = send!(class("NSBundle"), "mainBundle" => Id);
    let is_an_application = !text_of(send!(bundle, "bundleIdentifier" => Id)).is_empty();
    let center = if is_an_application {
        send!(class("UNUserNotificationCenter"), "currentNotificationCenter" => Id)
    } else {
        std::ptr::null_mut()
    };
    send!(center, "setDelegate:", Id = listener => ());
    if !center.is_null() {
        ask_for_notes(center);
    }
    drop(pool);

    let icon = TrayIcon { item, center, may: RefCell::new(false), ends: RefCell::new(false) };
    let mut shown = Vec::new();
    let mut next = Instant::now();
    while !*icon.ends.borrow() {
        let _pool = Pool::new();
        if Instant::now() >= next {
            owner.tick(&icon);
            let menu = owner.menu();
            if menu != shown {
                icon.show_menu(&menu, listener);
                shown = menu;
            }
            next = Instant::now() + interval;
        }
        // (What is told on another thread does not end the waiting.)
        let long = next.saturating_duration_since(Instant::now()).min(Duration::from_millis(300));
        let event = next_event(app, long.as_secs_f64());
        if !event.is_null() {
            send!(app, "sendEvent:", Id = event => ());
        }
        for what in told() {
            match what {
                Told::Chosen(id) => {
                    owner.chosen(id as u32, &icon);
                    next = Instant::now(); // The menu may say something else now.
                }
                Told::Opened => owner.clicked(false),
                Told::NoteClicked => owner.clicked(true),
                Told::Notes(yes) => {
                    *icon.may.borrow_mut() = yes;
                    if !yes {
                        crate::logfile::launcher("macOS shows no notifications of Vigil itself");
                    }
                }
            }
        }
    }
    send!(bar, "removeStatusItem:", Id = item => ());
}
