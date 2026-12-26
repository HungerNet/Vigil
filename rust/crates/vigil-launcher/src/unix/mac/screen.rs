//! The window on macOS: one of AppKit's without its title, in which the frames are shown as a picture.

use super::Event;
use crate::sys::objc::{Id, Image, Point, Pool, Rect, application, class, next_event, rect_of, send, string};
use crate::view::{H, W};
use crate::window::Place;

#[derive(Debug)]
pub struct Native {
    app: Id,
    window: Id,
    layer: Id,
    scale: f32,
    /// The last mouse button that was pressed, for moving the window.
    pressed: Id,
    mouse: Point,
    inside: bool,
}

const TITLED: usize = 1;
/// The window's content goes on below its title.
const WHOLE: usize = 1 << 15;
/// In front of the windows of other applications.
const FLOATING: isize = 3;

impl Native {
    pub fn open(place: Place) -> Result<Native, String> {
        let _pool = Pool::new();
        // (Without a screen, as over a network, there is none.)
        let screen = send!(class("NSScreen"), "mainScreen" => Id);
        if screen.is_null() {
            return Err("no display".into());
        }
        let app = application(place == Place::Middle);
        send!(app, "finishLaunching" => ());
        let free = rect_of(screen, "visibleFrame");
        let (w, h) = (f64::from(W), f64::from(H));
        // From the left lower corner. What comes by itself appears below the menu bar's icons.
        let (x, y) = match place {
            Place::Middle => (free.x + (free.w - w) / 2.0, free.y + (free.h - h) * 0.6),
            Place::Corner => (free.x + free.w - w - 16.0, free.y + free.h - h - 16.0),
        };
        let window = send!(class("NSWindow"), "alloc" => Id);
        let window = send!(window, "initWithContentRect:styleMask:backing:defer:",
            Rect = Rect { x, y, w, h }, usize = TITLED | WHOLE, usize = 2, bool = false => Id);
        if window.is_null() {
            return Err("macOS gives no window".into());
        }
        send!(window, "setReleasedWhenClosed:", bool = false => ());
        send!(window, "setTitle:", Id = string(&format!("Vigil {}", crate::VERSION)) => ());
        send!(window, "setTitleVisibility:", isize = 1 => ());
        send!(window, "setTitlebarAppearsTransparent:", bool = true => ());
        send!(window, "setMovable:", bool = true => ());
        send!(window, "setFrameOrigin:", Point = Point { x, y } => ());
        let view = send!(window, "contentView" => Id);
        send!(view, "setWantsLayer:", bool = true => ());
        let scale = send!(window, "backingScaleFactor" => f64).clamp(1.0, 4.0) as f32;
        let layer = send!(view, "layer" => Id);
        send!(layer, "setContentsScale:", f64 = f64::from(scale) => ());
        Ok(Native {
            app,
            window,
            layer,
            scale,
            pressed: std::ptr::null_mut(),
            mouse: Point { x: -1.0, y: -1.0 },
            inside: false,
        })
    }

    pub fn scale(&self) -> f32 {
        self.scale
    }

    pub fn edge(&self) -> crate::picture::Edge {
        crate::picture::Edge::Systems
    }

    pub fn show(&mut self, quietly: bool) {
        let _pool = Pool::new();
        if quietly {
            // Also over a game that has the whole screen, and without the keyboard.
            const EVERYWHERE: usize = 1 | 1 << 8;
            send!(self.window, "setCollectionBehavior:", usize = EVERYWHERE => ());
            send!(self.window, "setLevel:", isize = FLOATING => ());
            send!(self.window, "orderFrontRegardless" => ());
        } else {
            self.to_front();
        }
    }

    pub fn to_front(&mut self) {
        let _pool = Pool::new();
        send!(self.app, "activateIgnoringOtherApps:", bool = true => ());
        send!(self.window, "makeKeyAndOrderFront:", Id = std::ptr::null_mut() => ());
    }

    pub fn raise(&mut self, stays: bool) {
        let _pool = Pool::new();
        send!(self.window, "setLevel:", isize = FLOATING => ());
        send!(self.window, "orderFrontRegardless" => ());
        if !stays {
            send!(self.window, "setLevel:", isize = 0 => ());
        }
    }

    pub fn set_hand(&mut self, on: bool) {
        let _pool = Pool::new();
        let cursor = class("NSCursor");
        let cursor = if on { send!(cursor, "pointingHandCursor" => Id) } else { send!(cursor, "arrowCursor" => Id) };
        send!(cursor, "set" => ());
    }

    /// The window goes with the mouse until its button is let go.
    pub fn drag(&mut self) {
        if !self.pressed.is_null() {
            send!(self.window, "performWindowDragWithEvent:", Id = self.pressed => ());
        }
    }

    pub fn put(&mut self, pixels: &[u8], size: (usize, usize)) {
        let _pool = Pool::new();
        let image = Image::new(pixels, size, false);
        let transaction = class("CATransaction");
        send!(transaction, "begin" => ());
        send!(transaction, "setDisableActions:", bool = true => ());
        send!(self.layer, "setContents:", Id = image.0 => ());
        send!(transaction, "commit" => ());
    }

    fn keep_pressed(&mut self, event: Id) {
        send!(self.pressed, "release" => ());
        self.pressed = send!(event, "retain" => Id);
    }

    pub fn events(&mut self) -> Vec<Event> {
        let _pool = Pool::new();
        let mut out = Vec::new();
        // (Asked for, not waited for: movements over a window that is not the active one are not told.)
        let mouse = send!(self.window, "mouseLocationOutsideOfEventStream" => Point);
        let inside = (0.0..f64::from(W)).contains(&mouse.x) && (0.0..f64::from(H)).contains(&mouse.y);
        if inside && (mouse != self.mouse || !self.inside) {
            out.push(self.at(mouse));
        } else if self.inside && !inside {
            out.push(Event::Leave);
        }
        (self.mouse, self.inside) = (mouse, inside);
        loop {
            let event = next_event(self.app, 0.0);
            if event.is_null() {
                break;
            }
            let of_the_window = send!(event, "window" => Id) == self.window;
            match send!(event, "type" => usize) {
                1 if of_the_window => {
                    self.keep_pressed(event);
                    out.push(self.at(send!(event, "locationInWindow" => Point)));
                    out.push(Event::Down);
                    if !send!(self.app, "isActive" => bool) {
                        self.to_front();
                    }
                }
                2 if of_the_window => {
                    out.push(self.at(send!(event, "locationInWindow" => Point)));
                    out.push(Event::Up);
                }
                10 => {
                    const COMMAND: usize = 1 << 20;
                    let with_command = send!(event, "modifierFlags" => usize) & COMMAND != 0;
                    match send!(event, "keyCode" => u16) {
                        53 => out.push(Event::Escape),
                        36 | 76 => out.push(Event::Enter),
                        // Command with Q or W.
                        12 | 13 if with_command => out.push(Event::Close),
                        _ => {}
                    }
                }
                _ => send!(self.app, "sendEvent:", Id = event => ()),
            }
        }
        out
    }

    fn at(&self, p: Point) -> Event {
        Event::Move(p.x as f32 * self.scale, (f64::from(H) - p.y) as f32 * self.scale)
    }
}

impl Drop for Native {
    fn drop(&mut self) {
        let _pool = Pool::new();
        send!(self.pressed, "release" => ());
        send!(self.window, "close" => ());
        send!(self.window, "release" => ());
    }
}
