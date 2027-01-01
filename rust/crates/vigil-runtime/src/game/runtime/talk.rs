//! The game's chat: lines read, alerts and briefings written, and `/vigil`.

use super::super::after_match::{say_line, typed_report};
use super::super::alerts::{
    ReportClick, alert_marks, build_alert_json, build_alert_legacy, build_reminder_json, chat_prefix,
};
use super::super::chat_language::{NickInfo, briefing_line, build_briefing, resolve_player};
use super::super::greeting::{announces_last_second, announces_start, named_opponent};
use super::super::mc::{play_sound, print_chat, print_json_chat, send_chat_message};
use super::super::minecraft_util::{lower_ascii, trim};
use super::super::presence::{self, Scene, Shares};
use super::{Core, cat};
use crate::discord::Activity;
use crate::log;
use crate::services::ServicesCaller;
use crate::utilities::{self, ActivityKind};
use vigil_detection::matchtracker::matches_game_end;
use vigil_formats::servers::{Kind, reason_of, report_line};
use vigil_formats::trace::WorldFrame;
use vigil_jni::jni::{Jni, Obj};
use vigil_ui::sound::{GameNote, GameSound};

/// So many players the reminder names.
const REMIND_AT_MOST: usize = 5;
/// With more players around, the first hit of others is no beginning of the user's match.
const MOST_IN_A_MATCH: usize = 10;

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
            self.hear_the_start(&line, now);
            self.hear_the_end(&line, now);
            if self.pending_chat.len() < 64 {
                self.pending_chat.push(line);
            }
        }
    }

    /// So long to wait before "glhf"; `None`: it is not to be said here.
    fn glhf_wait(&self) -> Option<f64> {
        let wanted = self.on("utilities.autoGlhf") && self.servers.kind() != Kind::Smp;
        wanted.then(|| self.settings.get_number("utilities.autoGlhf.wait", 0.0))
    }

    /// The server's word that the match begins, or that it does in a second. (On Hypixel the sidebar says so as well, but later.)
    fn hear_the_start(&mut self, line: &[u8], now: f64) {
        let wait = self.glhf_wait();
        if announces_last_second(line) {
            self.greeting.announced(wait.map(|wait| wait + 1000.0), now);
        } else if !self.hypixel && (announces_start(line) || named_opponent(line).is_some()) {
            self.greeting.announced(wait, now);
        }
    }

    /// "glhf", if the match has just begun.
    pub(super) fn greet(&mut self, env: &dyn Jni, mc: Obj, frame: &WorldFrame, now: f64) {
        // (In a crowd the first hit is between others, as a rule: a lobby where people fight.)
        let crowd = frame.players.len() > MOST_IN_A_MATCH;
        let (wait, pvp) = (self.glhf_wait(), !self.hypixel && self.servers.kind() == Kind::Pvp && !crowd);
        self.greeting.place(frame.context, pvp, wait, now);
        // (The game is asked only until the match is known.)
        if pvp && wait.is_some() && self.greeting.is_open() {
            let dressed = frame.players.len() <= 2
                && if crate::names::is_modern() {
                    self.extras.wears_a_chestplate(env, mc)
                } else {
                    self.extras_1_8_9.wears_a_chestplate(env, mc, frame)
                };
            self.greeting.dressed(dressed, wait, now);
        }
        if self.greeting.due(now) && wait.is_some() {
            self.say(env, mc, ActivityKind::AutoGlhf, "utilities.autoGlhf.message", "glhf", "began");
        }
    }

    /// Says a message of the user's as the match began or ended.
    fn say(&self, env: &dyn Jni, mc: Obj, kind: ActivityKind, setting: &str, usual: &str, when: &str) {
        let message = self.settings.find(setting).map_or(&b""[..], |s| s.text.as_slice());
        let line = say_line(message, usual, self.hypixel);
        if send_chat_message(env, mc, &line) {
            let said = format!("Sent \u{201c}{}\u{201d} as the match {when}", String::from_utf8_lossy(&line));
            utilities::add(kind, said, false);
        }
    }

    /// The server's word that the match is over.
    fn hear_the_end(&mut self, line: &[u8], now: f64) {
        if !matches_game_end(line) || !self.host.query_state().in_match || self.servers.kind() == Kind::Smp {
            return;
        }
        let gg = self.on("utilities.autoGg").then(|| self.settings.get_number("utilities.autoGg.wait", 0.0));
        let (count, remind) = (self.host.query_state().match_count, self.on("utilities.reportReminder"));
        self.greeting.ended();
        self.after_match.ended(count, &self.server_host, gg, remind, now);
    }

    /// The world is about to change: what is to be known of the match has to be kept now.
    pub(super) fn leave_the_match(&mut self, now: f64) {
        self.greeting.world_changed();
        let state = self.host.query_state();
        let playing =
            (state.in_match && self.servers.kind() != Kind::Smp).then_some((state.match_count, state.match_started_ms));
        let remind = self.on("utilities.reportReminder");
        // (Asked for only if somebody is to be reminded: it is a question to the engine.)
        let players = if remind { self.host.query_players() } else { &[] };
        self.after_match.left(playing, &self.server_host, players, remind, now);
    }

    /// "gg", and whom the user confirmed and did not report.
    pub(super) fn after_the_match(&mut self, env: &dyn Jni, mc: Obj, now: f64) {
        if self.after_match.gg_due(now) && self.on("utilities.autoGg") {
            self.say(env, mc, ActivityKind::AutoGg, "utilities.autoGg.message", "gg", "ended");
        }
        let host = &mut self.host;
        let who = self.after_match.to_remind(&self.server_host, || host.query_players().to_vec(), now);
        if who.is_empty() || !self.on("utilities.reportReminder") {
            return;
        }
        let what = if who.len() == 1 {
            "1 player you confirmed is".into()
        } else {
            format!("{} players you confirmed are", who.len())
        };
        let names = who.iter().map(|o| String::from_utf8_lossy(&o.name)).collect::<Vec<_>>().join(", ");
        utilities::add(ActivityKind::ReportReminder, format!("Not reported yet: {names}"), true);
        print_chat(env, mc, &cat(&[&chat_prefix(), format!("\u{a7}7{what} not reported yet:").as_bytes()]));
        for o in who.iter().take(REMIND_AT_MOST) {
            let line = report_line(self.servers.report(), &o.name, o.reason.as_bytes());
            let text = self.after_match.offer(&line, &o.name);
            if !print_json_chat(env, mc, &build_reminder_json(o, ReportClick { line: &line, text: &text })) {
                print_chat(env, mc, &cat(&[&chat_prefix(), "\u{a7}7Report with \u{a7}f".as_bytes(), &line]));
            }
        }
        if who.len() > REMIND_AT_MOST {
            let more = format!("\u{a7}7and {} more, in \u{a7}f/vigil records", who.len() - REMIND_AT_MOST);
            print_chat(env, mc, &cat(&[&chat_prefix(), more.as_bytes()]));
        }
    }

    /// A command was entered in the chat that may be a report.
    pub(super) fn note_typed_report(&mut self, typed: &[u8]) {
        if !typed.starts_with(b"/") {
            return;
        }
        if let Some(name) = typed_report(typed, self.servers.report(), self.host.query_players()) {
            self.after_match.note_report(&name, self.last_pump_ms);
        }
    }

    /// A click in the chat that reports: its line, to send.
    pub(super) fn clicked_report(&mut self) -> bool {
        let Some((line, name)) = self.after_match.clicked(&self.chat_input) else { return false };
        log::write(b"runtime", b"a report was clicked");
        self.after_match.note_report(&name, self.last_pump_ms);
        self.pending_reports.push_back(line);
        true
    }

    pub(super) fn dispatch_alerts(&mut self, env: &dyn Jni, mc: Obj) {
        if self.host.query_state().alert_seq <= self.alert_seq {
            return;
        }
        let of_match = self.host.query_state().match_count;
        for a in self.host.query_alerts(self.alert_seq) {
            if a.seq <= self.alert_seq {
                continue;
            }
            self.alert_seq = a.seq;
            self.presence.flag(of_match, &a.player_key);
            self.films.mark(&a);
            if self.on("alerts.chat") {
                let cm = alert_marks(&a);
                let check = String::from_utf8_lossy(&a.check_name).into_owned();
                let line = report_line(self.servers.report(), &a.name, reason_of(&check).as_bytes());
                let text = self.on("alerts.clickReport").then(|| self.after_match.offer(&line, &a.name));
                let report = text.as_deref().map(|text| ReportClick { line: &line, text });
                if !print_json_chat(env, mc, &build_alert_json(&a, report, &cm)) {
                    print_chat(env, mc, &build_alert_legacy(&a, &cm));
                }
            }
            if matches!(self.settings.find("alerts.tone").map_or(0, |s| s.i()), 1 | 3) {
                play_sound(env, mc, GameNote { sound: GameSound::Pling, pitch: 1.6, volume: 0.25 });
            }
        }
    }

    /// What Discord shows now, if the player wants it to.
    pub(super) fn tell_discord(&mut self, now: f64) {
        if !self.presence.due(now) {
            return;
        }
        let shown = self.on(presence::ON).then(|| self.scene_for_discord(now));
        // (A replay is no game that somebody plays.)
        if !vigil_jni::record::replaying() {
            crate::discord::show(shown);
        }
    }

    fn scene_for_discord(&mut self, now: f64) -> Activity {
        let shares = Shares { game: self.on(presence::GAME), numbers: self.on(presence::NUMBERS) };
        let st = self.host.query_state();
        let (in_match, of_match, began) = (st.in_match, st.match_count, st.match_started_ms);
        let players = if shares.numbers && in_match {
            self.host.query_players().iter().filter(|p| p.in_this_game && !p.local).count()
        } else {
            0
        };
        let flagged = self.presence.flagged(of_match);
        let (since, ago) = if in_match { (Some(of_match), now - began) } else { (None, now - self.started_ms) };
        let since = self.presence.since(since, ago, crate::sys::time_now());
        let (context, title) = self.context.of_this_world();
        let scene = Scene {
            minecraft: &crate::names::place().minecraft,
            in_world: self.presence.is_in_world(now),
            replay: self.in_a_film(),
            address: &self.server_host,
            hypixel: self.hypixel,
            context,
            title,
            in_match,
            players,
            flagged,
        };
        presence::activity(&scene, shares, since)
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
