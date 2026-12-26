//! The window where there is no Windows: its frames are drawn in memory ([`Paper`]), and the system only shows them and says what happens to it.

use crate::picture::Paper;
use crate::window::{Draw, Place, Window, button_at};
use std::time::{Duration, Instant};

#[cfg(target_os = "macos")]
#[path = "mac/screen.rs"]
mod system;
#[cfg(not(target_os = "macos"))]
#[path = "x11.rs"]
mod system;

pub use system::Native;

/// What happens to the window. Places in pixels from its left upper corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Move(f32, f32),
    Leave,
    Down,
    Up,
    Enter,
    Escape,
    Close,
    /// Something of it has to be shown again.
    Bare,
}

/// The shortest time between two frames: each is drawn by the processor, and nothing in them moves fast.
const FRAME: Duration = Duration::from_millis(30);

#[derive(Debug)]
pub struct Screen {
    native: Native,
    paper: Paper,
    mouse: (f32, f32),
    down: bool,
    clicked: bool,
    enter: bool,
    /// What is on the screen.
    shown: Vec<u8>,
    drawn: Instant,
}

const AWAY: (f32, f32) = (-1.0, -1.0);

/// The four faces, which this program carries.
fn set_fonts() {
    vigil_ui::font::set_font_data([
        include_bytes!("../../../../../assets/fonts/Inter-Regular.ttf"),
        include_bytes!("../../../../../assets/fonts/Inter-Medium.ttf"),
        include_bytes!("../../../../../assets/fonts/Inter-SemiBold.ttf"),
        include_bytes!("../../../../../assets/fonts/InterDisplay-SemiBold.ttf"),
    ]);
}

impl Screen {
    /// Err: there is no screen to show it on.
    pub fn open(place: Place) -> Result<Screen, String> {
        set_fonts();
        let native = Native::open(place)?;
        let paper = Paper::new(native.scale());
        let drawn = Instant::now();
        Ok(Screen { native, paper, mouse: AWAY, down: false, clicked: false, enter: false, shown: Vec::new(), drawn })
    }

    fn over_a_button(&self) -> bool {
        button_at(&self.paper.buttons, self.mouse.0, self.mouse.1).is_some()
    }

    /// False: the window is to close.
    fn take(&mut self, event: Event) -> bool {
        match event {
            Event::Move(x, y) => {
                self.mouse = (x / self.paper.scale, y / self.paper.scale);
                self.native.set_hand(self.over_a_button());
            }
            Event::Leave => self.mouse = AWAY,
            // It is moved by what is not a button.
            Event::Down if self.over_a_button() => self.down = true,
            Event::Down => self.native.drag(),
            Event::Up => self.clicked |= std::mem::take(&mut self.down),
            Event::Enter => self.enter = true,
            Event::Bare => self.shown.clear(),
            Event::Escape | Event::Close => return false,
        }
        true
    }
}

impl Window for Screen {
    fn pump(&mut self) -> bool {
        std::thread::sleep(FRAME.saturating_sub(self.drawn.elapsed()));
        self.drawn = Instant::now();
        let events = self.native.events();
        events.into_iter().all(|e| self.take(e))
    }
    fn show(&mut self) {
        self.native.show(false);
    }
    fn show_quietly(&mut self) {
        self.native.show(true);
    }
    fn to_front(&mut self) {
        self.native.to_front();
    }
    fn raise(&mut self, stays: bool) {
        self.native.raise(stays);
    }
    fn draw(&mut self, frame: Draw<'_>) {
        let pixels = self.paper.draw(frame, self.mouse, self.native.edge());
        if pixels != self.shown {
            self.native.put(&pixels, self.paper.size);
            self.shown = pixels;
        }
    }
    fn taken(&mut self) -> (Option<i32>, bool) {
        let clicked = std::mem::take(&mut self.clicked);
        let clicked = clicked.then(|| button_at(&self.paper.buttons, self.mouse.0, self.mouse.1)).flatten();
        (clicked, std::mem::take(&mut self.enter))
    }
}
