//! The game around the players in Minecraft 1.21.11 and later: the server, the sidebar, the chat, sounds and screens. What `game/mc.rs` is
//! for 1.8.9, which passes its calls on to this one.
//!
//! What Vigil prints it still writes in the old way: a text with § codes, and an alert as the JSON of a 1.8.9 chat line. The game of today
//! draws the codes as well; the JSON is taken apart here ([`Client::print_alert`]).

use super::ids::{Find, bindings, int, object, static_object, text};
use crate::game::minecraft_util::strip_minecraft_formatting;
use crate::game::sampler::BindingReport;
use crate::log;
use vigil_formats::json::{self, Value};
use vigil_jni::jni::{Arg, Fid, Jni, Mid, Obj, jni_failed};
use vigil_ui::sound::{GameNote, GameSound};

bindings! {
    c"net/minecraft/client/Minecraft" {
        field player = c"player" c"Lnet/minecraft/client/player/LocalPlayer;";
        field gui = c"gui" c"Lnet/minecraft/client/gui/Gui;";
        field screen = c"screen" c"Lnet/minecraft/client/gui/screens/Screen;" [before V26_2];
        method set_screen = c"setScreen" c"(Lnet/minecraft/client/gui/screens/Screen;)V" [before V26_2];
        method connection = c"getConnection" c"()Lnet/minecraft/client/multiplayer/ClientPacketListener;";
        method server = c"getCurrentServer" c"()Lnet/minecraft/client/multiplayer/ServerData;";
        method sounds = c"getSoundManager" c"()Lnet/minecraft/client/sounds/SoundManager;";
        method frame_limit = c"getFramerateLimitTracker" c"()Lcom/mojang/blaze3d/platform/FramerateLimitTracker;";
    }
    c"com/mojang/blaze3d/platform/FramerateLimitTracker" {
        method input_came = c"onInputReceived" c"()V";
    }
    c"net/minecraft/client/multiplayer/ServerData" {
        field server_address = c"ip" c"Ljava/lang/String;";
    }
    c"net/minecraft/client/multiplayer/ClientPacketListener" {
        method send_chat = c"sendChat" c"(Ljava/lang/String;)V";
        method send_command = c"sendCommand" c"(Ljava/lang/String;)V";
        method scoreboard = c"scoreboard" c"()Lnet/minecraft/world/scores/Scoreboard;";
        method commands = c"getCommands" c"()Lcom/mojang/brigadier/CommandDispatcher;" [before V26_4];
    }
    c"net/minecraft/client/multiplayer/ClientCommonPacketListenerImpl" {
        method command_box = c"commandSuggestions" c"()Lnet/minecraft/commands/SuggestionBox;" [since V26_4];
    }
    c"net/minecraft/commands/CommandBox" {
        field boxed_commands = c"dispatcher" c"Lcom/mojang/brigadier/CommandDispatcher;" [since V26_4];
    }
    c"com/mojang/brigadier/CommandDispatcher" {
        method root = c"getRoot" c"()Lcom/mojang/brigadier/tree/RootCommandNode;";
        method register = c"register" c"(Lcom/mojang/brigadier/builder/LiteralArgumentBuilder;)Lcom/mojang/brigadier/tree/LiteralCommandNode;";
    }
    c"com/mojang/brigadier/tree/CommandNode" {
        method command_named = c"getChild" c"(Ljava/lang/String;)Lcom/mojang/brigadier/tree/CommandNode;";
    }
    c"com/mojang/brigadier/builder/LiteralArgumentBuilder" {
        class word;
        static_method new_word = c"literal" c"(Ljava/lang/String;)Lcom/mojang/brigadier/builder/LiteralArgumentBuilder;";
    }
    c"com/mojang/brigadier/builder/RequiredArgumentBuilder" {
        class value;
        static_method new_value = c"argument" c"(Ljava/lang/String;Lcom/mojang/brigadier/arguments/ArgumentType;)Lcom/mojang/brigadier/builder/RequiredArgumentBuilder;";
    }
    c"com/mojang/brigadier/builder/ArgumentBuilder" {
        method then = c"then" c"(Lcom/mojang/brigadier/builder/ArgumentBuilder;)Lcom/mojang/brigadier/builder/ArgumentBuilder;";
    }
    c"com/mojang/brigadier/arguments/StringArgumentType" {
        class any_text;
        static_method new_any_text = c"greedyString" c"()Lcom/mojang/brigadier/arguments/StringArgumentType;";
    }
    c"net/minecraft/world/scores/Scoreboard" {
        method displayed = c"getDisplayObjective" c"(Lnet/minecraft/world/scores/DisplaySlot;)Lnet/minecraft/world/scores/Objective;";
        method scores = c"listPlayerScores" c"(Lnet/minecraft/world/scores/Objective;)Ljava/util/Collection;";
        method team_of = c"getPlayersTeam" c"(Ljava/lang/String;)Lnet/minecraft/world/scores/PlayerTeam;";
    }
    c"net/minecraft/world/scores/DisplaySlot" {
        value sidebar = c"SIDEBAR" c"Lnet/minecraft/world/scores/DisplaySlot;";
    }
    c"net/minecraft/world/scores/Objective" {
        method objective_name = c"getDisplayName" c"()Lnet/minecraft/network/chat/Component;";
    }
    c"net/minecraft/world/scores/PlayerScoreEntry" {
        method score_owner = c"owner" c"()Ljava/lang/String;";
        method score = c"value" c"()I";
        method score_text = c"display" c"()Lnet/minecraft/network/chat/Component;";
    }
    c"net/minecraft/world/scores/PlayerTeam" {
        method prefix = c"getPlayerPrefix" c"()Lnet/minecraft/network/chat/Component;";
        method suffix = c"getPlayerSuffix" c"()Lnet/minecraft/network/chat/Component;";
    }
    c"net/minecraft/client/gui/Gui" {
        method chat = c"getChat" c"()Lnet/minecraft/client/gui/components/ChatComponent;" [before V26_2];
        field hud = c"hud" c"Lnet/minecraft/client/gui/Hud;" [since V26_2];
        method gui_screen = c"screen" c"()Lnet/minecraft/client/gui/screens/Screen;" [since V26_2];
        method gui_set_screen = c"setScreen" c"(Lnet/minecraft/client/gui/screens/Screen;)V" [since V26_2];
    }
    c"net/minecraft/client/gui/Hud" {
        method hud_chat = c"getChat" c"()Lnet/minecraft/client/gui/components/ChatComponent;" [since V26_2];
    }
    c"net/minecraft/client/gui/components/ChatComponent" {
        field messages = c"allMessages" c"Ljava/util/List;";
        method add_message = c"addMessage" c"(Lnet/minecraft/network/chat/Component;)V";
        method add_sent = c"addRecentChat" c"(Ljava/lang/String;)V";
    }
    c"net/minecraft/client/GuiMessage" {
        method message = c"content" c"()Lnet/minecraft/network/chat/Component;";
    }
    c"net/minecraft/network/chat/Component" {
        class component;
        static_method literal = c"literal" c"(Ljava/lang/String;)Lnet/minecraft/network/chat/MutableComponent;";
        method string = c"getString" c"()Ljava/lang/String;";
    }
    c"net/minecraft/network/chat/MutableComponent" {
        method set_style = c"setStyle" c"(Lnet/minecraft/network/chat/Style;)Lnet/minecraft/network/chat/MutableComponent;";
    }
    c"net/minecraft/network/chat/Style" {
        value no_style = c"EMPTY" c"Lnet/minecraft/network/chat/Style;";
        method with_click = c"withClickEvent" c"(Lnet/minecraft/network/chat/ClickEvent;)Lnet/minecraft/network/chat/Style;";
        method with_hover = c"withHoverEvent" c"(Lnet/minecraft/network/chat/HoverEvent;)Lnet/minecraft/network/chat/Style;";
    }
    c"net/minecraft/network/chat/ClickEvent$RunCommand" {
        class run_command;
        method new_run_command = c"<init>" c"(Ljava/lang/String;)V";
    }
    c"net/minecraft/network/chat/ClickEvent$SuggestCommand" {
        class suggest_command;
        method new_suggest_command = c"<init>" c"(Ljava/lang/String;)V";
    }
    c"net/minecraft/network/chat/HoverEvent$ShowText" {
        class show_text;
        method new_show_text = c"<init>" c"(Lnet/minecraft/network/chat/Component;)V";
    }
    c"net/minecraft/client/gui/screens/ChatScreen" {
        class chat_screen;
        field chat_field = c"input" c"Lnet/minecraft/client/gui/components/EditBox;";
    }
    c"net/minecraft/client/gui/screens/TitleScreen" {
        class title_screen;
    }
    c"net/minecraft/client/gui/screens/PauseScreen" {
        class pause_screen;
    }
    c"net/minecraft/client/gui/screens/options/OptionsScreen" {
        class options_screen;
    }
    c"net/minecraft/client/gui/screens/multiplayer/JoinMultiplayerScreen" {
        class servers_screen;
    }
    c"net/minecraft/client/gui/components/EditBox" {
        method field_text = c"getValue" c"()Ljava/lang/String;";
    }
    c"net/minecraft/client/sounds/SoundManager" {
        method play = c"play" c"(Lnet/minecraft/client/resources/sounds/SoundInstance;)Lnet/minecraft/client/sounds/SoundEngine$PlayResult;";
    }
    c"net/minecraft/client/resources/sounds/SimpleSoundInstance" {
        class ui_sound;
        static_method new_ui_sound = c"forUI" c"(Lnet/minecraft/sounds/SoundEvent;FF)Lnet/minecraft/client/resources/sounds/SimpleSoundInstance;" [before V26_4];
        static_method new_ui_sound_at = c"forUI" c"(Lnet/minecraft/core/Holder;FF)Lnet/minecraft/client/resources/sounds/SimpleSoundInstance;" [since V26_4];
    }
    c"net/minecraft/sounds/SoundEvents" {
        value button = c"UI_BUTTON_CLICK" c"Lnet/minecraft/core/Holder$Reference;" [before V26_4];
        value button_holder = c"UI_BUTTON_CLICK" c"Lnet/minecraft/core/Holder;" [since V26_4];
        value harp = c"NOTE_BLOCK_HARP" c"Lnet/minecraft/core/Holder$Reference;" [before V26_4];
        value harp_holder = c"NOTE_BLOCK_HARP" c"Lnet/minecraft/core/Holder;" [since V26_4];
        value bass = c"NOTE_BLOCK_BASS" c"Lnet/minecraft/core/Holder$Reference;" [before V26_4];
        value bass_holder = c"NOTE_BLOCK_BASS" c"Lnet/minecraft/core/Holder;" [since V26_4];
        value hat = c"NOTE_BLOCK_HAT" c"Lnet/minecraft/core/Holder$Reference;" [before V26_4];
        value hat_holder = c"NOTE_BLOCK_HAT" c"Lnet/minecraft/core/Holder;" [since V26_4];
        value pling = c"NOTE_BLOCK_PLING" c"Lnet/minecraft/core/Holder$Reference;" [before V26_4];
        value pling_holder = c"NOTE_BLOCK_PLING" c"Lnet/minecraft/core/Holder;" [since V26_4];
        value chest_open = c"CHEST_OPEN" c"Lnet/minecraft/sounds/SoundEvent;";
        value chest_close = c"CHEST_CLOSE" c"Lnet/minecraft/sounds/SoundEvent;";
        value orb = c"EXPERIENCE_ORB_PICKUP" c"Lnet/minecraft/sounds/SoundEvent;";
        value level_up = c"PLAYER_LEVELUP" c"Lnet/minecraft/sounds/SoundEvent;";
        value pop = c"ITEM_PICKUP" c"Lnet/minecraft/sounds/SoundEvent;";
    }
    c"net/minecraft/core/Holder" {
        class holder;
        method held_sound = c"value" c"()Ljava/lang/Object;";
        static_method hold_sound = c"direct" c"(Ljava/lang/Object;)Lnet/minecraft/core/Holder;" [since V26_4];
    }
    c"java/util/Collection" {
        method to_array = c"toArray" c"()[Ljava/lang/Object;";
    }
    c"java/util/List" {
        method list_size = c"size" c"()I";
        method list_get = c"get" c"(I)Ljava/lang/Object;";
    }
}

/// What `game/chat.rs` reads the chat with: the list of a `ChatComponent`'s messages, `List.size` and `get`, a message's text, and that as a
/// Java string.
#[derive(Clone, Copy, Debug)]
pub struct ChatIds {
    pub lines: Fid,
    pub size: Mid,
    pub get: Mid,
    pub component: Mid,
    pub text: Mid,
}

/// The game, looked up once (module docs).
#[derive(Clone, Copy, Debug)]
pub struct Client {
    ids: Ids,
}

/// Runs `f` with room for `n` local references, which are given back; what it returns stays, as a new one.
fn framed(env: &dyn Jni, n: i32, f: impl FnOnce() -> Obj) -> Obj {
    if env.push_local_frame(n) != 0 {
        jni_failed(env);
        return Obj::NULL;
    }
    let result = f();
    jni_failed(env);
    env.pop_local_frame(result)
}

impl Client {
    pub fn look_up(env: &dyn Jni, find: Find) -> Client {
        let mut report = BindingReport::default();
        let ids = Ids::find(env, find, &mut report);
        let missing = if report.notes.is_empty() { String::new() } else { format!("; {}", report.notes.join(", ")) };
        let found = format!("client: {} of {}{missing}", report.total - report.missing, report.total);
        log::write(b"runtime", found.as_bytes());
        Client { ids }
    }

    #[cfg(test)]
    fn release(&self, env: &dyn Jni) {
        self.ids.kept().into_iter().for_each(|o| env.delete_global_ref(o));
    }

    /// A field's object, or null.
    fn field(env: &dyn Jni, obj: Obj, field: Fid) -> Obj {
        if obj.is_null() || field.is_null() {
            return Obj::NULL;
        }
        let value = env.get_object_field(obj, field);
        if jni_failed(env) { Obj::NULL } else { value }
    }

    /// A component's words, without codes.
    fn words(&self, env: &dyn Jni, component: Obj) -> Vec<u8> {
        strip_minecraft_formatting(&text(env, object(env, component, self.ids.string, &[])))
    }

    /// The address of the server the player is on, as they entered it; None in a world of their own.
    pub fn server_host(&self, env: &dyn Jni, mc: Obj) -> Option<Vec<u8>> {
        let mut host = None;
        framed(env, 8, || {
            let server = object(env, mc, self.ids.server, &[]);
            let address = Client::field(env, server, self.ids.server_address);
            if !address.is_null() {
                host = Some(text(env, address)).filter(|h| !h.is_empty());
            }
            Obj::NULL
        });
        host
    }

    /// The sidebar's title and its lines from the bottom up, as `game/context.rs` has them from 1.8.9; both empty without a sidebar. None: no
    /// player.
    pub fn sidebar(&self, env: &dyn Jni, mc: Obj) -> Option<(Vec<u8>, Vec<Vec<u8>>)> {
        let d = &self.ids;
        let mut found = None;
        framed(env, 32, || {
            if Client::field(env, mc, d.player).is_null() {
                return Obj::NULL;
            }
            let (title, lines) = found.insert(Default::default());
            let board = object(env, object(env, mc, d.connection, &[]), d.scoreboard, &[]);
            let shown = object(env, board, d.displayed, &[Arg::L(d.sidebar)]);
            if shown.is_null() {
                return Obj::NULL;
            }
            *title = self.words(env, object(env, shown, d.objective_name, &[]));
            let scores = object(env, object(env, board, d.scores, &[Arg::L(shown)]), d.to_array, &[]);
            *lines = self.lines(env, board, scores);
            Obj::NULL
        });
        found
    }

    /// The lines that the game shows of these scores: the fifteen highest, equal ones by name, without the hidden ones.
    fn lines(&self, env: &dyn Jni, board: Obj, scores: Obj) -> Vec<Vec<u8>> {
        let d = &self.ids;
        let mut shown: Vec<(i32, String, i32)> = Vec::new();
        for i in 0..if scores.is_null() { 0 } else { env.get_array_length(scores).min(256) } {
            framed(env, 8, || {
                let score = env.get_object_array_element(scores, i);
                let owner = object(env, score, d.score_owner, &[]);
                let value = int(env, score, d.score, &[]).filter(|_| !owner.is_null());
                let owner = String::from_utf8_lossy(&text(env, owner)).to_lowercase();
                if let Some(value) = value.filter(|_| !owner.starts_with('#')) {
                    shown.push((-value, owner, i));
                }
                Obj::NULL
            });
        }
        shown.sort();
        shown.truncate(15);
        let mut lines = Vec::new();
        for (_, _, i) in shown.into_iter().rev() {
            framed(env, 16, || {
                let score = env.get_object_array_element(scores, i);
                let owner = object(env, score, d.score_owner, &[]);
                if owner.is_null() {
                    return Obj::NULL;
                }
                let team = object(env, board, d.team_of, &[Arg::L(owner)]);
                let own = object(env, score, d.score_text, &[]);
                let name =
                    if own.is_null() { strip_minecraft_formatting(&text(env, owner)) } else { self.words(env, own) };
                let part = |method| self.words(env, object(env, team, method, &[]));
                lines.push([part(d.prefix), name, part(d.suffix)].concat());
                Obj::NULL
            });
        }
        lines
    }

    /// The chat (a local reference), or null.
    pub fn chat(&self, env: &dyn Jni, mc: Obj) -> Obj {
        let d = &self.ids;
        framed(env, 4, || {
            let gui = Client::field(env, mc, d.gui);
            if d.hud.is_null() {
                object(env, gui, d.chat, &[])
            } else {
                object(env, Client::field(env, gui, d.hud), d.hud_chat, &[])
            }
        })
    }

    pub fn chat_ids(&self) -> ChatIds {
        let d = &self.ids;
        ChatIds { lines: d.messages, size: d.list_size, get: d.list_get, component: d.message, text: d.string }
    }

    /// A text with § codes as the game's own.
    fn literal(&self, env: &dyn Jni, coded: &[u8]) -> Obj {
        let d = &self.ids;
        if d.component.is_null() || d.literal.is_null() {
            return Obj::NULL;
        }
        let made = env.call_static_object_method(d.component, d.literal, &[Arg::L(env.new_string_utf(coded))]);
        if jni_failed(env) { Obj::NULL } else { made }
    }

    /// `new class(of)`, or null.
    fn made(env: &dyn Jni, class: Obj, constructor: Mid, of: Obj) -> Obj {
        if class.is_null() || constructor.is_null() || of.is_null() {
            return Obj::NULL;
        }
        let made = env.new_object(class, constructor, &[Arg::L(of)]);
        if jni_failed(env) { Obj::NULL } else { made }
    }

    /// `obj.method(arg)` without an answer.
    fn tell(env: &dyn Jni, obj: Obj, method: Mid, arg: Obj) -> bool {
        if obj.is_null() || method.is_null() {
            return false;
        }
        env.call_void_method(obj, method, &[Arg::L(arg)]);
        !jni_failed(env)
    }

    fn add_line(&self, env: &dyn Jni, mc: Obj, make: impl FnOnce() -> Obj) -> bool {
        let mut added = false;
        framed(env, 32, || {
            let line = make();
            added = !line.is_null() && Client::tell(env, self.chat(env, mc), self.ids.add_message, line);
            Obj::NULL
        });
        added
    }

    /// A line in the chat that only the player sees.
    pub fn print(&self, env: &dyn Jni, mc: Obj, coded: &[u8]) -> bool {
        self.add_line(env, mc, || self.literal(env, coded))
    }

    /// An alert in the chat (`game/alerts.rs`): its line, what it says under the pointer, and what a click does. False when a part of it
    /// cannot be made.
    pub fn print_alert(&self, env: &dyn Jni, mc: Obj, alert: &[u8]) -> bool {
        let Ok(alert) = json::parse(alert) else { return false };
        let (click, hover) = (alert.get("clickEvent"), alert.get("hoverEvent"));
        let d = &self.ids;
        self.add_line(env, mc, || {
            let (kind, constructor) = match click.get("action").as_bytes() {
                b"run_command" => (d.run_command, d.new_run_command),
                _ => (d.suggest_command, d.new_suggest_command),
            };
            let click = Client::made(env, kind, constructor, env.new_string_utf(click.get("value").as_bytes()));
            let hover = Client::made(env, d.show_text, d.new_show_text, self.literal(env, &coded(hover.get("value"))));
            if click.is_null() || hover.is_null() || d.no_style.is_null() {
                return Obj::NULL;
            }
            let style = object(env, d.no_style, d.with_click, &[Arg::L(click)]);
            let style = object(env, style, d.with_hover, &[Arg::L(hover)]);
            if style.is_null() {
                return Obj::NULL;
            }
            object(env, self.literal(env, &coded(&alert)), d.set_style, &[Arg::L(style)])
        })
    }

    /// The player says something, or gives a command (`/who`).
    pub fn send(&self, env: &dyn Jni, mc: Obj, said: &[u8]) -> bool {
        let (method, said) = match said.strip_prefix(b"/") {
            Some(command) => (self.ids.send_command, command),
            None => (self.ids.send_chat, said),
        };
        let mut sent = false;
        framed(env, 8, || {
            let connection = object(env, mc, self.ids.connection, &[]);
            sent = Client::tell(env, connection, method, env.new_string_utf(said));
            Obj::NULL
        });
        sent
    }

    /// Puts `/vigil` among the commands that the chat suggests, unless it is there: the server sends that list, and a new one replaces it. The
    /// list is only for typing: nothing about it goes to the server.
    pub fn offer_command(&self, env: &dyn Jni, mc: Obj) {
        let d = &self.ids;
        framed(env, 48, || {
            let connection = object(env, mc, d.connection, &[]);
            let commands = if d.commands.is_null() {
                Client::field(env, object(env, connection, d.command_box, &[]), d.boxed_commands)
            } else {
                object(env, connection, d.commands, &[])
            };
            let root = object(env, commands, d.root, &[]);
            if root.is_null() || d.command_named.is_null() {
                return Obj::NULL;
            }
            let word =
                |name: &str| static_object(env, d.word, d.new_word, &[Arg::L(env.new_string_utf(name.as_bytes()))]);
            let there = env.call_object_method(root, d.command_named, &[Arg::L(env.new_string_utf(b"vigil"))]);
            if jni_failed(env) || !there.is_null() {
                return Obj::NULL;
            }
            let mut vigil = word("vigil");
            let any_text = static_object(env, d.any_text, d.new_any_text, &[]);
            let player = [Arg::L(env.new_string_utf(b"player")), Arg::L(any_text)];
            let player = if any_text.is_null() { any_text } else { static_object(env, d.value, d.new_value, &player) };
            // What `Core::run_command` knows, and a player's name, or the chat would show it in red.
            for part in ["help", "reset", "search", "status"].map(word).into_iter().chain([player]) {
                if !part.is_null() {
                    vigil = object(env, vigil, d.then, &[Arg::L(part)]);
                }
            }
            if !vigil.is_null() {
                object(env, commands, d.register, &[Arg::L(vigil)]);
            }
            Obj::NULL
        });
    }

    /// Someone is there. After a minute without a key or a click the game draws 30 pictures a second, after ten minutes 10, and it does not see
    /// what Vigil's menu keeps to itself.
    pub fn somebody_is_there(&self, env: &dyn Jni, mc: Obj) {
        framed(env, 4, || {
            let limit = object(env, mc, self.ids.frame_limit, &[]);
            if !limit.is_null() && !self.ids.input_came.is_null() {
                env.call_void_method(limit, self.ids.input_came, &[]);
            }
            Obj::NULL
        });
    }

    /// Into what the arrow keys bring back in the chat.
    pub fn add_to_sent(&self, env: &dyn Jni, mc: Obj, said: &[u8]) {
        framed(env, 8, || {
            Client::tell(env, self.chat(env, mc), self.ids.add_sent, env.new_string_utf(said));
            Obj::NULL
        });
    }

    /// One of the game's own sounds, as its menus play them: heard the same wherever the player is.
    pub fn play_sound(&self, env: &dyn Jni, mc: Obj, note: GameNote) {
        let d = &self.ids;
        // Some of them the game keeps in a holder. Until 26.4 it plays what is in one, since then only a holder.
        let (held, bare) = match note.sound {
            GameSound::Button => ([d.button, d.button_holder], Obj::NULL),
            GameSound::Harp => ([d.harp, d.harp_holder], Obj::NULL),
            GameSound::Bass => ([d.bass, d.bass_holder], Obj::NULL),
            GameSound::Hat => ([d.hat, d.hat_holder], Obj::NULL),
            GameSound::Pling => ([d.pling, d.pling_holder], Obj::NULL),
            GameSound::ChestOpen => ([Obj::NULL; 2], d.chest_open),
            GameSound::ChestClose => ([Obj::NULL; 2], d.chest_close),
            GameSound::Orb => ([Obj::NULL; 2], d.orb),
            GameSound::LevelUp => ([Obj::NULL; 2], d.level_up),
            GameSound::Pop => ([Obj::NULL; 2], d.pop),
        };
        let held = held.into_iter().find(|o| !o.is_null()).unwrap_or(Obj::NULL);
        let new = if d.new_ui_sound_at.is_null() { d.new_ui_sound } else { d.new_ui_sound_at };
        if d.ui_sound.is_null() || new.is_null() || (held.is_null() && bare.is_null()) {
            return;
        }
        framed(env, 8, || {
            let what = if d.new_ui_sound_at.is_null() {
                if held.is_null() { bare } else { object(env, held, d.held_sound, &[]) }
            } else if !held.is_null() {
                held
            } else if d.holder.is_null() || d.hold_sound.is_null() {
                Obj::NULL
            } else {
                env.call_static_object_method(d.holder, d.hold_sound, &[Arg::L(bare)])
            };
            if jni_failed(env) || what.is_null() {
                return Obj::NULL;
            }
            let given = [Arg::L(what), Arg::F(note.pitch), Arg::F(note.volume)];
            let sound = env.call_static_object_method(d.ui_sound, new, &given);
            if !jni_failed(env) && !sound.is_null() {
                object(env, object(env, mc, d.sounds, &[]), d.play, &[Arg::L(sound)]);
            }
            Obj::NULL
        });
    }

    /// The open screen (a local reference), or null.
    pub fn screen(&self, env: &dyn Jni, mc: Obj) -> Obj {
        let d = &self.ids;
        if d.gui_screen.is_null() {
            return Client::field(env, mc, d.screen);
        }
        framed(env, 4, || object(env, Client::field(env, mc, d.gui), d.gui_screen, &[]))
    }

    /// Who shows a screen, and with what (`setScreen`), for `mc::display_screen`; null when it was not found.
    pub fn set_screen(&self, env: &dyn Jni, mc: Obj) -> (Obj, Mid) {
        let d = &self.ids;
        if d.gui_set_screen.is_null() { (mc, d.set_screen) } else { (Client::field(env, mc, d.gui), d.gui_set_screen) }
    }

    pub fn is_chat(&self, env: &dyn Jni, screen: Obj) -> bool {
        !self.ids.chat_screen.is_null() && env.is_instance_of(screen, self.ids.chat_screen)
    }

    /// `mc::lets_vigil_open`, for an open screen.
    pub fn lets_vigil_open(&self, env: &dyn Jni, screen: Obj) -> bool {
        let d = &self.ids;
        let screens = [d.title_screen, d.pause_screen, d.options_screen, d.servers_screen];
        screens.into_iter().any(|class| !class.is_null() && env.is_instance_of(screen, class))
    }

    /// What is typed in the chat.
    pub fn typed(&self, env: &dyn Jni, chat_screen: Obj) -> Vec<u8> {
        let mut typed = Vec::new();
        framed(env, 8, || {
            let field = Client::field(env, chat_screen, self.ids.chat_field);
            typed = text(env, object(env, field, self.ids.field_text, &[]));
            Obj::NULL
        });
        typed
    }
}

/// The § codes of a 1.8.9 chat component's parts, each with its color and its text.
fn coded(component: &Value) -> Vec<u8> {
    const COLORS: [&str; 16] = [
        "black",
        "dark_blue",
        "dark_green",
        "dark_aqua",
        "dark_red",
        "dark_purple",
        "gold",
        "gray",
        "dark_gray",
        "blue",
        "green",
        "aqua",
        "red",
        "light_purple",
        "yellow",
        "white",
    ];
    let mut out = Vec::new();
    for part in component.get("extra").items() {
        let color = COLORS.iter().position(|c| c.as_bytes() == part.get("color").as_bytes()).unwrap_or(15);
        out.extend_from_slice(format!("\u{a7}{color:x}").as_bytes());
        if part.get("bold").as_bool() {
            out.extend_from_slice("\u{a7}l".as_bytes());
        }
        out.extend_from_slice(part.get("text").as_bytes());
    }
    out
}

#[cfg(test)]
mod tests;
