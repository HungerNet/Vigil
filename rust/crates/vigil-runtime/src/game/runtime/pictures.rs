//! Vigil's menu in the game, its pictures and the world highlight.

use super::super::alerts::{chat_prefix, clicked_player};
use super::super::chat_language::{HighlightStyle, highlight_style};
use super::super::class_finder::find_class;
use super::super::mc::{
    add_to_sent_history, chat_input_text, current_screen, display_screen, is_chat_screen, is_menu_screen,
    new_blank_screen, print_chat, send_chat_message,
};
use super::super::modern::input;
use super::super::world_render::render_suspect_highlights;
use super::{Runtime, cat, logf, now_ms};
use crate::game::failure;
use crate::log;
use crate::ui_driver::{EngineRef, UiState};
use std::cell::RefCell;
use vigil_jni::jni::{Jni, Obj};

impl Runtime {
    /// After the policy's stop: the menu host screen's global reference is released (once).
    pub fn release_menu_screen(&mut self, env: &dyn Jni) {
        let c = &mut self.core;
        if !c.menu_screen.is_null() {
            env.delete_global_ref(c.menu_screen);
            c.menu_screen = Obj::NULL;
        }
        c.forget_the_screen_before(env);
        c.offer(env, Obj::NULL);
    }

    fn clear_open_requests(&mut self) {
        let c = &mut self.core;
        c.focus_request.clear();
        c.open_page.clear();
        c.search_requested = false;
        c.search_request.clear();
    }

    /// `handleMenu`: the menu's host screen, chat commands and reports.
    pub(super) fn handle_menu(&mut self, env: &dyn Jni, mc: Obj) {
        let screen = current_screen(env, mc);
        let chat = !screen.is_null() && is_chat_screen(env, screen);
        let c = &mut self.core;
        c.screen_open = !screen.is_null();
        c.chat_open = chat;
        let (mut clicked, mut reported) = (None, false);
        if chat {
            let before = std::mem::replace(&mut c.chat_input, chat_input_text(env, screen));
            // Once a click: the game may refuse to close the chat.
            if c.chat_input != before {
                clicked = clicked_player(&c.chat_input).map(<[u8]>::to_vec);
                reported = c.clicked_report();
            }
        }
        c.menu_on_screen = !screen.is_null() && !c.menu_screen.is_null() && env.is_same_object(screen, c.menu_screen);
        if chat && clicked.is_none() && !reported && input::from_the_game() {
            let own = c.keyboard.own_chat(env, screen, &c.chat_input);
            if !own.is_null() {
                display_screen(env, mc, own);
                env.delete_local_ref(own);
            }
        }
        let command = std::mem::take(&mut c.pending_command);
        let reports = std::mem::take(&mut c.pending_reports);
        if !command.is_empty() {
            if chat {
                display_screen(env, mc, Obj::NULL);
            }
            add_to_sent_history(env, mc, &command);
            c.run_command(env, mc, &command);
        } else if let Some(name) = clicked {
            log::write(b"runtime", b"a chat alert was clicked");
            display_screen(env, mc, Obj::NULL);
            c.open_player(&name);
        } else if reported {
            // Before the line is sent: the server may open its own window for the rest.
            display_screen(env, mc, Obj::NULL);
        }
        for line in reports {
            send_chat_message(env, mc, &line);
        }
        let from_a_list = crate::names::place().by_mod && !self.core.menu_on_screen && self.ui.available();
        if from_a_list && is_menu_screen(env, screen) {
            let before = std::mem::replace(&mut self.core.before_offered, Obj::NULL);
            if self.core.keep_menu_screen(env, screen, before) {
                log::write(b"runtime", b"menu opened from a list of mods");
                app!(self, open());
            }
            if !before.is_null() {
                env.delete_global_ref(before);
            }
        }
        let open_reason = std::mem::take(&mut self.core.open_request);
        let refused = open_reason != 0 && !self.core.menu_on_screen && !self.ui.available();
        if refused {
            logf(b"runtime", format!("menu open request refused: the interface is {}", self.ui.status().mode));
            let why = if self.ui.state() == UiState::Stopped { "stopped after an error" } else { "could not start" };
            let line = cat(&[
                &chat_prefix(),
                "\u{a7}cVigil's menu is unavailable until the game restarts \u{a7}7(its interface ".as_bytes(),
                why.as_bytes(),
                b"). Detection, chat alerts, and the highlight continue.",
            ]);
            print_chat(env, mc, &line);
            self.clear_open_requests();
        } else if open_reason != 0 && !self.core.menu_on_screen {
            let what = if open_reason == 1 { "key binding" } else { "chat command" };
            logf(b"runtime", format!("menu open request: {what}"));
            // (Its key lets it open only over some screens. Not back to the chat that a command was typed in.)
            let before = if open_reason == 1 { screen } else { Obj::NULL };
            let blank = new_blank_screen(env, !before.is_null());
            if blank.is_null() {
                log::write(b"runtime", b"menu open failed: could not create the host screen");
                let line = cat(&[
                    &chat_prefix(),
                    "\u{a7}cVigil could not open its menu. Open Status with /vigil status after reopening.".as_bytes(),
                ]);
                print_chat(env, mc, &line);
            } else if display_screen(env, mc, blank) {
                if !self.core.keep_menu_screen(env, blank, before) {
                    log::write(b"runtime", b"menu open failed: NewGlobalRef(host screen) returned null");
                    display_screen(env, mc, Obj::NULL);
                    let line = cat(&[
                        &chat_prefix(),
                        "\u{a7}cVigil could not retain its menu screen. See the runtime log.".as_bytes(),
                    ]);
                    print_chat(env, mc, &line);
                } else {
                    app!(self, open());
                    log::write(b"runtime", b"menu opened successfully");
                    if !self.core.focus_request.is_empty() {
                        let key = std::mem::take(&mut self.core.focus_request);
                        app!(self, focus_player(&key));
                    }
                    if !self.core.open_page.is_empty() {
                        let page = std::mem::take(&mut self.core.open_page);
                        app!(self, open_to(&page, b"", b"", b""));
                    }
                    if self.core.search_requested {
                        let query = std::mem::take(&mut self.core.search_request);
                        app!(self, open_search(&query));
                        self.core.search_requested = false;
                    }
                }
            } else {
                log::write(b"runtime", b"menu open failed: host rejected the screen");
                let line =
                    cat(&[&chat_prefix(), "\u{a7}cVigil could not open its menu. See the runtime log.".as_bytes()]);
                print_chat(env, mc, &line);
            }
            if !blank.is_null() {
                env.delete_local_ref(blank);
            }
        }
        if app!(self, is_open()) && !self.core.menu_on_screen && !self.core.menu_screen.is_null() {
            log::write(b"runtime", b"menu host screen is no longer current; closing Vigil UI");
            app!(self, force_close());
        }
        if app!(self, close_finished()) {
            if self.core.menu_on_screen && !display_screen(env, mc, self.core.screen_before) {
                let which = if self.core.screen_before.is_null() { "a null screen" } else { "the screen before" };
                logf(b"runtime", format!("menu close failed: Minecraft did not accept {which}"));
            }
            self.core.forget_the_screen_before(env);
            app!(self, acknowledge_closed());
            let c = &mut self.core;
            if !c.menu_screen.is_null() {
                env.delete_global_ref(c.menu_screen);
                c.menu_screen = Obj::NULL;
            }
            c.menu_on_screen = false;
        }
        self.core.menu_visible = app!(self, is_open());
        if !screen.is_null() {
            env.delete_local_ref(screen);
        }
    }

    /// For a mod list (`sys/entries.rs`): a new screen for the menu, which opens once the game shows it; null when there is no menu.
    pub fn screen_for_a_mod_list(&mut self, env: &dyn Jni, before: Obj) -> Obj {
        if !self.initialized || !self.ui.available() {
            return Obj::NULL;
        }
        self.core.offer(env, before);
        new_blank_screen(env, true)
    }

    /// `onRenderEntities`: the suspect highlight in the world pass.
    pub fn on_render_entities(&mut self, env: &dyn Jni, mc: Obj, _mc_class: Obj) {
        let c = &mut self.core;
        if !self.initialized || !c.on("highlight.enabled") {
            return;
        }
        let hs = c.highlight_settings();
        let thickness = c.settings.get_number("highlight.thickness", 2.0);
        let ui = RefCell::new(&mut self.ui);
        let colors = |confidence: f32| {
            let (sev, ver) = ui.borrow_mut().highlight_colors(confidence);
            (sev as i32, ver as i32)
        };
        let players = c.host.query_players();
        render_suspect_highlights(env, mc, thickness, &mut |id: i32, s: &mut HighlightStyle| match highlight_style(
            players, id, &hs, &colors,
        ) {
            Some(style) => {
                *s = style;
                true
            }
            None => false,
        });
    }

    /// The suspect highlight of a game without that pass (1.21.11), after it has drawn a frame: where the suspects are on the screen, for
    /// the interface to draw. In 1.8.9 it does nothing.
    pub fn mark_suspects(&mut self, env: &dyn Jni, mc: Obj) {
        if !crate::names::is_modern() {
            return;
        }
        let c = &mut self.core;
        let mut suspects: Vec<(i32, HighlightStyle)> = Vec::new();
        if c.on("highlight.enabled") && !c.menu_on_screen {
            let mut hs = c.highlight_settings();
            // What checks in beta find accuses nobody, unless the user wants that. Whom the user confirmed is shown.
            if !c.on("alerts.trial") {
                hs.threshold = f32::INFINITY;
            }
            let ui = RefCell::new(&mut self.ui);
            let colors = |confidence: f32| {
                let (sev, ver) = ui.borrow_mut().highlight_colors(confidence);
                (sev as i32, ver as i32)
            };
            let players = c.host.query_players();
            let style = |id: i32| Some((id, highlight_style(players, id, &hs, &colors)?));
            suspects.extend(players.iter().filter(|p| p.present && !p.local).filter_map(|p| style(p.entity_id)));
        }
        let mut marked = Vec::new();
        if !suspects.is_empty() {
            let line = c.settings.get_number("highlight.thickness", 2.0) as f32;
            marked = c.highlight.marked(env, mc, find_class, &suspects, line);
        }
        app!(self, set_marked(&marked));
    }

    /// `onSwapBuffers`: the interface frame.
    pub fn on_swap_buffers(&mut self, hdc: usize) {
        if !self.initialized || hdc == 0 {
            return;
        }
        let c = &mut self.core;
        let wnd = c.env.window_from_dc(hdc);
        let render_window = if wnd != 0 { wnd } else { c.hwnd };
        if render_window == 0 {
            return;
        }
        if c.hwnd == 0 {
            c.hwnd = render_window;
        }
        self.frame_in(render_window);
    }

    /// A frame for which the game calls Vigil, where it draws Vigil's picture (`modern/picture.rs`).
    pub fn on_game_draws(&mut self, env: &dyn Jni, mc: Obj, graphics: Obj) {
        if !self.initialized {
            return;
        }
        // The window that Vigil began with may be gone: NeoForge has one of its own while it loads.
        match self.core.env.game_window() {
            0 => {}
            now => self.core.hwnd = now,
        }
        let window = self.core.hwnd;
        if input::from_the_game() {
            let Some((w, h)) = self.core.keyboard.size(env, mc) else { return };
            self.frame(window, w, h);
            if self.core.menu_visible {
                let shape = app!(self, cursor());
                self.core.keyboard.point(env, graphics, shape);
            }
        } else if window != 0 {
            self.frame_in(window);
        } else {
            return;
        }
        self.core.picture.show(env, mc, graphics);
    }

    fn frame_in(&mut self, window: usize) {
        if let Some([l, t, r, b]) = self.core.env.client_rect(window) {
            self.frame(window, r - l, b - t);
        }
    }

    pub(super) fn frame(&mut self, window: usize, w: i32, h: i32) {
        let c = &mut self.core;
        if w <= 0 || h <= 0 {
            return;
        }
        c.frames_in_window += 1;
        if !c.launcher_signaled {
            logf(b"runtime", format!("UI render path active (window={window:016X}, size={w}x{h})"));
            log::write(b"vigil", b"Vigil ready");
            app!(self, show_activation());
            failure::plant_inside(failure::entry::SWAP_BUFFERS);
            self.core.env.signal_launcher();
            crate::new_version::it_draws(&self.core.data_dir);
            // Last: after a failure on the way here the next frame does it.
            self.core.launcher_signaled = true;
            self.core.activation_chat_pending = true;
        }
        let hud = self.core.on("alerts.toast");
        let now = now_ms();
        let c = &mut self.core;
        let engine = EngineRef::of(&mut c.host);
        let available = self.ui.available();
        failure::plant_inside(failure::entry::SWAP_BUFFERS);
        app!(self, render(&engine, w, h, now, hud));
        let visible = app!(self, is_open());
        // Players are marked in the menu only. Otherwise what was read of them this tick is as it was, in every picture until the next one.
        if available && (visible || self.core.menu_visible) {
            self.core.host.note_external_change();
        }
        if visible != self.core.last_rendered_menu_state {
            let state = if visible { "visible" } else { "hidden" };
            logf(b"runtime", format!("menu render state changed: {state} ({w}x{h})"));
            self.core.last_rendered_menu_state = visible;
        }
        self.core.menu_visible = visible;
    }
}
