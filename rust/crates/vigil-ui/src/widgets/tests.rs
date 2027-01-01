use super::*;
use crate::font::type_;
use crate::soft::Soft;

const NOTE: &str = "A note that is much too long for the narrow place that it was given";

/// One frame of a menu 600 × 400 with the mouse at `at`; `page` draws it.
fn frame(ui: &mut Ui, time: f64, at: (f32, f32), page: impl FnOnce(&mut Ui)) {
    (ui.input.mx, ui.input.my) = at;
    ui.r.begin(600, 400, 1.0, false);
    ui.begin_frame(time);
    page(ui);
    ui.end_frame();
    ui.r.end();
}

fn new_ui() -> Ui {
    let mut ui = Ui::new();
    ui.r = Renderer::with_backend(Box::new(Soft::new(600, 400)));
    ui
}

/// The note at (100, 100), 80 wide.
fn note(ui: &mut Ui) {
    ui.fonts.draw(&mut ui.r, &type_::BODY, 100.0, 100.0, NOTE, Color::rgb(0xFFFFFF), Align::Left, 80.0);
}

/// What the tooltip says after the frame, if one was asked for.
fn tip(ui: &Ui) -> Option<&str> {
    ui.tip.requested.then_some(ui.tip.text.as_str())
}

#[test]
fn a_shortened_text_is_shown_in_full_under_the_mouse() {
    let mut ui = new_ui();
    frame(&mut ui, 1.0, (110.0, 105.0), note);
    assert_eq!(tip(&ui), Some(NOTE));
    assert_eq!(ui.tip.alpha, 0.0, "a tooltip waits a moment");
    for i in 1..60 {
        frame(&mut ui, 1.0 + f64::from(i) / 60.0, (110.0, 105.0), note);
    }
    assert!(ui.tip.alpha > 0.9);
    frame(&mut ui, 2.1, (300.0, 300.0), note);
    assert_eq!(tip(&ui), None, "the mouse is somewhere else");
}

#[test]
fn a_text_that_fits_needs_no_tooltip() {
    let mut ui = new_ui();
    frame(&mut ui, 1.0, (105.0, 105.0), |ui| {
        ui.fonts.draw(&mut ui.r, &type_::BODY, 100.0, 100.0, "Short", Color::rgb(0xFFFFFF), Align::Left, 80.0);
    });
    assert_eq!(tip(&ui), None);
}

#[test]
fn shortened_lines_are_one_text() {
    let mut ui = new_ui();
    let lines = |ui: &mut Ui| {
        ui.fonts.draw_wrapped(&mut ui.r, &type_::BODY, 100.0, 100.0, 80.0, NOTE, Color::rgb(0xFFFFFF), 2.0, 2);
    };
    frame(&mut ui, 1.0, (110.0, 105.0), lines);
    assert_eq!(tip(&ui), Some(NOTE), "over the first line, which is not shortened itself");
    assert_eq!(ui.fonts.cuts().len(), 1);
}

#[test]
fn the_pages_own_tooltip_comes_after_the_text() {
    let mut ui = new_ui();
    frame(&mut ui, 1.0, (110.0, 105.0), |ui| {
        note(ui);
        ui.tooltip(7, &Rect::new(90.0, 90.0, 100.0, 40.0), "Click to edit".into());
    });
    assert_eq!(tip(&ui), Some(format!("{NOTE}\nClick to edit").as_str()));
}

#[test]
fn the_keyboards_focus_shows_it_too() {
    let mut ui = new_ui();
    let row = |ui: &mut Ui| {
        ui.pressable(5, &Rect::new(90.0, 90.0, 200.0, 40.0));
        note(ui);
    };
    ui.set_keyboard_focus(5);
    frame(&mut ui, 1.0, (500.0, 300.0), row);
    assert_eq!(tip(&ui), Some(NOTE));
}

#[test]
fn what_the_mouse_cannot_reach_stays_silent() {
    let mut ui = new_ui();
    frame(&mut ui, 1.0, (110.0, 105.0), |ui| {
        ui.draw_behind(true);
        note(ui);
        ui.draw_behind(false);
    });
    assert_eq!(tip(&ui), None, "behind the search");
    frame(&mut ui, 1.1, (110.0, 105.0), |ui| {
        ui.r.push_clip(Rect::new(0.0, 200.0, 600.0, 200.0));
        note(ui);
        ui.r.pop_clip();
    });
    assert_eq!(tip(&ui), None, "scrolled out of sight");
    ui.popup = 9;
    ui.popup_rect = Rect::new(50.0, 50.0, 300.0, 200.0);
    frame(&mut ui, 1.2, (110.0, 105.0), note);
    assert_eq!(tip(&ui), None, "under an open list");
    frame(&mut ui, 1.3, (110.0, 105.0), |ui| ui.add_overlay(note));
    assert_eq!(tip(&ui), Some(NOTE), "in the open list");
    ui.popup = 0;
    ui.cut_text = false;
    frame(&mut ui, 1.4, (110.0, 105.0), note);
    assert_eq!(tip(&ui), None, "no menu is open, so there is no mouse");
}

#[test]
fn a_word_wider_than_the_line_is_broken_after_a_separator() {
    let mut fonts = Fonts::new();
    let path = "C:\\Users\\somebody\\AppData\\Local\\Vigil\\a-long-folder\\another";
    let lines = fonts.wrap(&type_::SMALL, path, 120.0);
    assert!(lines.len() > 1);
    assert_eq!(lines.concat(), path);
    for line in &lines {
        assert!(fonts.width(&type_::SMALL, line) <= 120.0, "{line}");
    }
    assert!(lines[..lines.len() - 1].iter().all(|l| l.ends_with(['\\', '-'])), "{lines:?}");
    let plain = "W".repeat(60);
    assert_eq!(fonts.wrap(&type_::SMALL, &plain, 120.0).concat(), plain);
    assert_eq!(fonts.wrap(&type_::SMALL, "WW", 1.0), ["W", "W"], "always one character at least");
}

#[test]
fn a_long_list_stays_inside_the_window() {
    // Near the top, in the middle, and at the bottom of a window 400 high.
    for (y, count) in [(20.0, 3), (20.0, 13), (200.0, 5), (200.0, 13), (350.0, 3), (350.0, 13)] {
        let mut ui = new_ui();
        let options: Vec<String> = (0..count).map(|i| format!("Option {i}")).collect();
        let id = 77;
        ui.popup = id;
        for i in 0..30 {
            frame(&mut ui, 1.0 + f64::from(i) / 60.0, (5.0, 5.0), |ui| {
                dropdown(ui, id, Rect::new(100.0, y, 200.0, 30.0), &options, &mut 0);
            });
        }
        let list = ui.popup_rect;
        assert!(
            list.h > 0.0 && list.y >= 0.0 && list.b() <= 400.0,
            "{count} options at {y}: {} to {}",
            list.y,
            list.b()
        );
    }
}
