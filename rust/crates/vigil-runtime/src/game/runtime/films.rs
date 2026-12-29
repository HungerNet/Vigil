//! Whole matches: recorded while they are played, and played again by the server on this computer (`crate::film`), which the game then joins.

use super::super::class_finder::find_class;
use super::super::film_recorder::FilmRecorder;
use super::super::mc::display_screen;
use super::record::stamp;
use super::{Core, logf};
use crate::clock;
use crate::film::{PORT, Server};
use crate::host::RuntimeAlert;
use crate::match_recorder::{self, MatchRecorder, Order};
use crate::names;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::UNIX_EPOCH;
use vigil_app::host::{FilmInfo, FilmsInfo};
use vigil_formats::film::{self, Head};
use vigil_formats::trace::WorldFrame;
use vigil_jni::jni::{Arg, Jni, Obj, jni_failed};

/// How much of a file its first lines take at the most (bytes).
const HEAD: u64 = 4096;
/// The list is read from the disk again after this time (ms).
const LIST_FOR: f64 = 3000.0;

#[derive(Debug, Default)]
pub(super) struct Films {
    matches: MatchRecorder,
    recorder: FilmRecorder,
    /// The film that is written.
    file: PathBuf,
    /// The one that is being opened, on a thread of its own.
    opening: Option<Receiver<Result<Server, String>>>,
    server: Option<Server>,
    problem: String,
    list: Vec<FilmInfo>,
    listed_at: Option<f64>,
}

impl Films {
    pub(super) fn mark(&mut self, a: &RuntimeAlert) {
        let why = a.reasons.first().map_or(&b""[..], |r| r);
        let what = [&a.check_name[..], why].join(" \u{b7} ".as_bytes());
        self.recorder.mark(&a.name, &what);
    }
}

fn open(file: &Path) -> Result<Server, String> {
    let bytes = std::fs::read(file).map_err(|e| e.to_string())?;
    let film = film::read(&bytes).ok_or("the file is damaged")?;
    Server::start(film, PORT).map_err(|e| e.to_string())
}

/// What the list says of a film; `None` for any other file.
fn about(file: &Path) -> Option<FilmInfo> {
    if !match_recorder::is_one(file) {
        return None;
    }
    let mut start = Vec::new();
    let f = std::fs::File::open(file).ok()?;
    let there = f.metadata().ok()?;
    f.take(HEAD).read_to_end(&mut start).ok()?;
    let head = film::head(&start)?;
    let when = head.started_epoch_ms as f64;
    let written = there.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs_f64() * 1e3;
    let text = |t: &[u8]| String::from_utf8_lossy(t).into_owned();
    Some(FilmInfo {
        file: file.file_name()?.to_string_lossy().into_owned(),
        server: text(&head.server),
        mode: text(&head.mode),
        when,
        length_ms: (written - when).max(0.0),
        bytes: there.len(),
    })
}

impl Core {
    fn films_folder(&self) -> PathBuf {
        self.data_dir.join("films")
    }

    /// One of the films, by its name. (Nothing else in the folder, and nothing outside it.)
    fn film_called(&self, name: &str) -> Option<PathBuf> {
        let file = self.films_folder().join(name);
        (!name.contains(['/', '\\']) && match_recorder::is_one(&file) && file.is_file()).then_some(file)
    }

    /// Records the match that is going on, if that is wanted.
    pub(super) fn record_film(&mut self, env: &dyn Jni, mc: Obj, frame: &WorldFrame, now: f64) {
        if names::is_modern() {
            return;
        }
        let wanted = self.on(match_recorder::FILMS) && !self.in_a_film();
        let in_match = self.host.query_state().in_match;
        match self.films.matches.follow(wanted, in_match, self.films.recorder.active(), now) {
            Some(Order::Start) => self.begin_film(env),
            Some(Order::Stop) => self.end_film(),
            None => {}
        }
        if self.films.recorder.active() && !self.films.recorder.tick(env, mc, frame) {
            self.end_film();
        }
    }

    fn begin_film(&mut self, env: &dyn Jni) {
        let folder = self.films_folder();
        let room = self.settings.get_number(match_recorder::FILM_ROOM, match_recorder::USUAL_FILM_ROOM);
        match_recorder::make_room(&folder, (room as u64) << 20);
        let file = folder.join(match_recorder::film_name(&stamp()));
        let server = if self.hypixel { b"Hypixel".to_vec() } else { self.server_host.clone() };
        let head = Head {
            game: names::game().version().into(),
            server,
            mode: self.context.of_this_world().1.to_vec(),
            started_epoch_ms: clock::epoch_ms() as u64,
        };
        match self.films.recorder.begin(env, &file, &head) {
            Ok(()) => logf(b"film", format!("recording {}", file.display())),
            Err(why) => logf(b"film", format!("the match is not recorded: {why}")),
        }
        self.films.file = file;
    }

    pub(super) fn end_film(&mut self) {
        if let Some((anything, about)) = self.films.recorder.end() {
            logf(b"film", format!("recorded: {about}"));
            if !anything {
                let _ = std::fs::remove_file(&self.films.file);
            }
            self.films.listed_at = None;
            // (Back in the match after the connection was lost: the rest of it is another film.)
            self.films.matches = MatchRecorder::default();
        }
    }

    // ── Watching ───────────────────────────────────────────────────────────────────────────────

    /// Whether the game is in one now: nobody is judged there.
    pub(super) fn in_a_film(&self) -> bool {
        let Some(server) = &self.films.server else { return false };
        let here = String::from_utf8_lossy(&self.server_host);
        here.rsplit_once(':')
            .is_some_and(|(host, port)| matches!(host, "localhost" | "127.0.0.1") && port == server.port().to_string())
    }

    pub(super) fn films_info(&mut self) -> FilmsInfo {
        let now = super::now_ms();
        if self.films.listed_at.is_none_or(|at| now - at > LIST_FOR) {
            self.films.listed_at = Some(now);
            let files = std::fs::read_dir(self.films_folder()).into_iter().flatten().flatten().map(|f| f.path());
            // (The one that is written now can be watched when it is whole.)
            let running = self.films.recorder.active().then(|| self.films.file.clone());
            let mut list: Vec<FilmInfo> =
                files.filter(|f| running.as_ref() != Some(f)).filter_map(|f| about(&f)).collect();
            list.sort_by(|a, b| b.file.cmp(&a.file));
            self.films.list = list;
        }
        FilmsInfo {
            supported: !names::is_modern(),
            recording: self.films.recorder.active(),
            opening: self.films.opening.is_some(),
            leaves: self.presence.is_in_world(now) && !self.in_a_film(),
            problem: self.films.problem.clone(),
            list: self.films.list.clone(),
        }
    }

    pub(super) fn delete_a_film(&mut self, name: &str) -> bool {
        let running = self.films.recorder.active().then(|| self.films.file.clone());
        let Some(file) = self.film_called(name).filter(|f| running.as_ref() != Some(f)) else { return false };
        self.films.listed_at = None;
        std::fs::remove_file(file).is_ok()
    }

    /// Reads the film and starts its server; the game joins it with a later tick.
    pub(super) fn open_film(&mut self, name: &str) -> bool {
        let Some(file) = self.film_called(name).filter(|_| self.films.opening.is_none() && !names::is_modern()) else {
            return false;
        };
        self.films.problem.clear();
        // (The port is free again for the next one.)
        self.films.server = None;
        let (tell, opened) = channel();
        let thread = std::thread::Builder::new().name("vigil-film-open".into());
        if thread.spawn(move || tell.send(open(&file))).is_ok() {
            self.films.opening = Some(opened);
        }
        self.films.opening.is_some()
    }

    /// Joins the film that was opened, on the game's own thread.
    pub(super) fn join_a_film(&mut self, env: &dyn Jni, mc: Obj) {
        let Some(opened) = &self.films.opening else {
            // (The game is somewhere else by now: nobody needs the server.)
            if self.films.server.is_some() && !self.in_a_film() && self.presence.is_in_world(super::now_ms()) {
                self.films.server = None;
            }
            return;
        };
        let result = match opened.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("its thread failed".into()),
            Ok(result) => result,
        };
        self.films.opening = None;
        let joined = result.and_then(|server| {
            let address = server.address();
            self.films.server = Some(server);
            join(env, mc, &address).then_some(address).ok_or_else(|| "the game did not join".to_string())
        });
        match joined {
            Ok(address) => {
                logf(b"film", format!("watching a match on {address}"));
                self.server_host = address.into_bytes();
                self.last_host_read = super::now_ms();
            }
            Err(why) => {
                logf(b"film", format!("the match could not be opened: {why}"));
                self.films.problem = why;
            }
        }
    }
}

/// As the game's own list of servers does it, after leaving where the player is.
fn join(env: &dyn Jni, mc: Obj, address: &str) -> bool {
    if env.push_local_frame(32) != 0 {
        jni_failed(env);
        return false;
    }
    let there = |o: Obj| (!jni_failed(env) && !o.is_null()).then_some(o);
    let done = (|| {
        let (connecting, data) = (
            there(find_class(env, c"net/minecraft/client/multiplayer/GuiConnecting"))?,
            there(find_class(env, c"net/minecraft/client/multiplayer/ServerData"))?,
        );
        let new_data = env.get_method_id(data, c"<init>", c"(Ljava/lang/String;Ljava/lang/String;Z)V");
        let kind = c"(Lnet/minecraft/client/gui/GuiScreen;Lnet/minecraft/client/Minecraft;Lnet/minecraft/client/multiplayer/ServerData;)V";
        let new_screen = env.get_method_id(connecting, c"<init>", kind);
        if jni_failed(env) || new_data.is_null() || new_screen.is_null() {
            return None;
        }
        let (name, address) = (there(env.new_string_utf(b"Vigil"))?, there(env.new_string_utf(address.as_bytes()))?);
        let server = there(env.new_object(data, new_data, &[Arg::L(name), Arg::L(address), Arg::Z(false)]))?;
        // The old server hears that the player has gone; without that its end would come in between.
        let class = there(env.get_object_class(mc))?;
        let field = env.get_field_id(class, c"theWorld", c"Lnet/minecraft/client/multiplayer/WorldClient;");
        if !jni_failed(env)
            && !field.is_null()
            && let Some(world) = there(env.get_object_field(mc, field))
        {
            let of = there(env.get_object_class(world))?;
            let leave = env.get_method_id(of, c"sendQuittingDisconnectingPacket", c"()V");
            if !jni_failed(env) && !leave.is_null() {
                env.call_void_method(world, leave, &[]);
                jni_failed(env);
            }
        }
        let screen = there(env.new_object(connecting, new_screen, &[Arg::L(Obj::NULL), Arg::L(mc), Arg::L(server)]))?;
        Some(display_screen(env, mc, screen))
    })();
    jni_failed(env);
    env.pop_local_frame(Obj::NULL);
    done.unwrap_or(false)
}
