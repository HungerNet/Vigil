//! The game's chat: lines read, alerts and briefings written, and `/vigil`.

use super::super::alerts::{alert_marks, build_alert_json, build_alert_legacy, chat_prefix};
use super::super::chat_language::{NickInfo, briefing_line, build_briefing, resolve_player};
use super::super::mc::{play_sound, print_chat, print_json_chat};
use super::super::minecraft_util::{lower_ascii, trim};
use super::{Core, cat};
use crate::services::ServicesCaller;
use vigil_formats::servers::{reason_of, report_line};
use vigil_jni::jni::{Jni, Obj};

impl Core {
    pub(super) fn read_chat(&mut self, env: &dyn Jni, mc: Obj, now: f64) {
        if now - self.last_chat_ms < 50.0 {
            return;
        }
        self.last_chat_ms = now;
        for line in self.chat.poll(env, mc) {
            let c = self.caller_set.then_some(&self.services as &dyn ServicesCaller);
            let pregame = self.context.bedwars_pregame();
            self.utilities.on_chat(c, &self.settings, &line, pregame, self.hypixel, now);
            self.services.on_chat_line(&line);
            if self.pending_chat.len() < 64 {
                self.pending_chat.push(line);
            }
        }
    }

    pub(super) fn dispatch_alerts(&mut self, env: &dyn Jni, mc: Obj) {
        if self.host.query_state().alert_seq <= self.alert_seq {
            return;
        }
        for a in self.host.query_alerts(self.alert_seq) {
            if a.seq <= self.alert_seq {
                continue;
            }
            self.alert_seq = a.seq;
            if self.on("alerts.chat") {
                let cm = alert_marks(&a);
                let check = String::from_utf8_lossy(&a.check_name).into_owned();
                let line = report_line(self.servers.report(), &a.name, reason_of(&check).as_bytes());
                let report = self.on("alerts.clickReport").then_some(line.as_slice());
                if !print_json_chat(env, mc, &build_alert_json(&a, report, &cm)) {
                    print_chat(env, mc, &build_alert_legacy(&a, &cm));
                }
            }
            if self.on("alerts.sound") {
                play_sound(env, mc, c"note.pling", 1.6);
            }
        }
    }

    pub(super) fn announce_match(&mut self, env: &dyn Jni, mc: Obj) {
        if !self.briefing_clock.due(self.host.query_state()) {
            return;
        }
        if self.settings.find("alerts.briefing").is_none_or(|m| m.i() != 2) {
            return;
        }
        let services = &self.services;
        let nicks = |key: &[u8]| {
            services.facade().find(key).map(|p| NickInfo {
                nicked: p.nicked,
                real_name: p.real_name.clone(),
                candidates: p.candidates.clone(),
            })
        };
        let line = briefing_line(&build_briefing(self.host.query_players(), Some(&nicks)));
        if !line.is_empty() {
            print_chat(env, mc, &line);
        }
    }

    /// `runCommand`: `/vigil …` typed in chat.
    pub(super) fn run_command(&mut self, env: &dyn Jni, mc: Obj, raw: &[u8]) {
        let args = trim(if raw.len() > 6 { &raw[6..] } else { b"" }).to_vec();
        let lower = lower_ascii(&args);
        const PAGES: [&[u8]; 7] =
            [b"overview", b"players", b"records", b"checks", b"utilities", b"settings", b"status"];
        if lower.is_empty() {
            self.open_request = 2;
            return;
        }
        if lower == b"help" {
            let line = cat(&[
                &chat_prefix(),
                "\u{a7}f/vigil \u{a7}7open  \u{a7}f/vigil <player> \u{a7}7investigate  \u{a7}f/vigil search <text>  "
                    .as_bytes(),
                "\u{a7}f/vigil status  \u{a7}f/vigil reset \u{a7}7new session".as_bytes(),
            ]);
            print_chat(env, mc, &line);
            return;
        }
        if lower == b"reset" {
            self.new_session_requested = true;
            return;
        }
        if let Some(p) = PAGES.iter().find(|p| **p == lower.as_slice()) {
            self.open_page = p.to_vec();
            self.open_request = 2;
            return;
        }
        if lower.starts_with(b"search") {
            self.search_request = trim(&args[6..]).to_vec();
            self.search_requested = true;
            self.open_request = 2;
            return;
        }
        self.open_player(&args);
    }

    /// Opens the menu on a player, or on a search for the name if the match has none like it.
    pub(super) fn open_player(&mut self, name: &[u8]) {
        self.focus_request = resolve_player(self.host.query_players(), &lower_ascii(name));
        if self.focus_request.is_empty() {
            self.search_request = name.to_vec();
            self.search_requested = true;
        }
        self.open_request = 2;
    }

    pub(super) fn signal_summary_text(&self) -> String {
        if !self.sampler.resolved() {
            return "Waiting for the game world".into();
        }
        let s = self.sampler.signals();
        let missing: Vec<&str> = [
            (s.server_positions, "server positions"),
            (s.head_rotation, "head rotation"),
            (s.move_attribute, "movement attribute"),
            (s.potions, "potion effects"),
            (s.blocks, "block probes"),
            (s.held_item, "held items"),
            (s.swing, "arm swings"),
            (s.hurt, "hurt animations"),
        ]
        .into_iter()
        .filter(|(ok, _)| !ok)
        .map(|(_, what)| what)
        .collect();
        if missing.is_empty() { "All signals available".into() } else { format!("Unavailable: {}", missing.join(", ")) }
    }
}
