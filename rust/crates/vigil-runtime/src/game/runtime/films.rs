//! Whole matches: recorded while they are played, and played again by the server on this computer (`crate::film`), which the game then joins.

use super::super::class_finder::find_class;
use super::super::film_recorder::{self, FilmRecorder, Open, Went};
use super::super::mc::display_screen;
use super::super::minecraft_util::read_minecraft_server_host;
use super::record::stamp;
use super::{Core, logf};
use crate::clock;
use crate::film::{PORT, Server};
use crate::host::RuntimeAlert;
use crate::match_recorder::{self, MatchRecorder, Order};
use crate::names;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::PoisonError;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::UNIX_EPOCH;
use vigil_app::host::{FilmInfo, FilmsInfo};
use vigil_formats::film::{self, Head};
use vigil_formats::servers::Kind;
use vigil_formats::storage;
use vigil_formats::trace::WorldFrame;
use vigil_jni::jni::{Arg, Jni, Obj, jni_failed};

/// How much of a file its first lines take at the most (bytes).
const HEAD: u64 = 4096;
/// The list is read from the disk again after this time (ms).
const LIST_FOR: f64 = 3000.0;
/// A match is one film up to this length; on an SMP, which has no end, each has half an hour (ticks).
const LONGEST: u32 = 3 * 60 * 60 * 20;
const PART_OF_AN_SMP: u32 = 30 * 60 * 20;

#[derive(Debug, Default)]
pub(super) struct Films {
    matches: MatchRecorder,
    recorder: FilmRecorder,
    /// The one that is being opened, on a thread of its own.
    opening: Option<Receiver<Result<Server, String>>>,
    server: Option<Server>,
    problem: String,
    pub(super) list: Vec<FilmInfo>,
    /// The list that is being read from the disk.
    listing: Option<Receiver<Vec<FilmInfo>>>,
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
    if film.head.game != names::game().version().as_bytes() {
        let version = String::from_utf8_lossy(&film.head.game).into_owned();
        return Err(format!("it was recorded in {version}: open it there"));
    }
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

fn is_open(open: &Open, file: &Path) -> bool {
    open.lock().unwrap_or_else(PoisonError::into_inner).iter().any(|f| f == file)
}

/// The newest first; of two with one name, the one in the first folder.
fn list(folders: &[PathBuf], open: &Open) -> Vec<FilmInfo> {
    let mut all: Vec<FilmInfo> = Vec::new();
    for file in folders.iter().filter_map(|f| std::fs::read_dir(f).ok()).flatten().flatten().map(|f| f.path()) {
        if !is_open(open, &file)
            && let Some(film) = about(&file)
            && !all.iter().any(|f| f.file == film.file)
        {
            all.push(film);
        }
    }
    all.sort_by_cached_key(|f| std::cmp::Reverse(match_recorder::begun(Path::new(&f.file))));
    all
}

fn find(data: &Path, chosen: &str, name: &str) -> Option<PathBuf> {
    if name.contains(['/', '\\']) || !match_recorder::is_one(Path::new(name)) {
        return None;
    }
    storage::places(data, chosen, storage::REPLAYS.1).into_iter().map(|f| f.join(name)).find(|f| f.is_file())
}

impl Core {
    /// Where the user wants this kind of files; empty: in Vigil's own folder.
    pub(super) fn chosen(&self, kind: (&str, &str)) -> String {
        self.settings.find(kind.0).map_or_else(String::new, |s| String::from_utf8_lossy(&s.text).into_owned())
    }

    /// One of the films, by its name. (Nothing else in the folders, and nothing outside them.) This asks the disk.
    fn film_called(&self, name: &str) -> Option<PathBuf> {
        find(&self.data_dir, &self.chosen(storage::REPLAYS), name)
    }

    /// Records what is played, if that is wanted: matches, and on an SMP everything.
    pub(super) fn record_film(&mut self, env: &dyn Jni, mc: Obj, frame: &WorldFrame, now: f64) {
        let (mut smp, wanted, plays) = self.is_for_a_film();
        // (An SMP is one long one.)
        let of = if smp { 0 } else { self.host.query_state().match_count };
        match self.films.matches.follow(wanted, plays.then_some(of), self.films.recorder.active(), now) {
            Some(Order::Start) => {
                // (The address is read every two seconds only, and may still be the one of the server before.)
                let class = env.get_object_class(mc);
                self.server_host = read_minecraft_server_host(env, mc, class).unwrap_or_default();
                env.delete_local_ref(class);
                jni_failed(env);
                self.servers.follow(&self.settings, &self.server_host);
                let (is_smp, wanted, plays) = self.is_for_a_film();
                if !(wanted && plays) {
                    self.films.matches = MatchRecorder::default();
                    return;
                }
                smp = is_smp;
                self.begin_film(env, mc, smp);
            }
            Some(Order::Stop) => self.end_film(env),
            None => {}
        }
        if !self.films.recorder.active() {
            return;
        }
        match self.films.recorder.tick(env, mc, frame, self.on(match_recorder::FILM_CHAT)) {
            Went::On => {}
            // (What follows is a film of its own: the oldest go first when there is no more room.)
            Went::Full => self.begin_film(env, mc, smp),
            // (Its thread has said why.)
            Went::Failed => self.films.listed_at = None,
        }
    }

    /// Whether this is an SMP, and whether films are wanted here, and whether something is played that is one.
    fn is_for_a_film(&mut self) -> (bool, bool, bool) {
        let smp = self.servers.kind() == Kind::Smp && !self.hypixel;
        let plays = if smp { self.on(match_recorder::FILM_SMPS) } else { self.host.query_state().in_match };
        (smp, self.on(match_recorder::FILMS) && !self.in_a_film(), plays)
    }

    fn begin_film(&mut self, env: &dyn Jni, mc: Obj, smp: bool) {
        let (data, chosen) = (self.data_dir.clone(), self.chosen(storage::REPLAYS));
        let room = self.settings.get_number(match_recorder::FILM_ROOM, match_recorder::USUAL_FILM_ROOM);
        let folder = move || {
            let (folder, found) = storage::place(&data, &chosen, storage::REPLAYS.1);
            if !found {
                logf(b"film", format!("the chosen folder was not found; recording to {}", folder.display()));
            }
            match_recorder::make_room(&folder, (room as u64) << 20);
            folder
        };
        let server = match (self.hypixel, smp) {
            (true, _) => b"Hypixel".to_vec(),
            (_, true) => self.servers.name().as_bytes().to_vec(),
            _ => self.server_host.clone(),
        };
        let mode = if smp { b"Survival".to_vec() } else { self.context.of_this_world().1.to_vec() };
        let head = Head {
            game: names::game().version().into(),
            server,
            mode,
            started_epoch_ms: clock::epoch_ms() as u64,
            ..Head::default()
        };
        let longest = if smp { PART_OF_AN_SMP } else { LONGEST };
        let name = Box::new(|| match_recorder::film_name(&stamp()));
        let order = film_recorder::Order { folder: Box::new(folder), name, head, longest };
        match self.films.recorder.begin(env, mc, order) {
            Ok(()) => logf(b"film", "recording".into()),
            Err(why) => logf(b"film", format!("nothing is recorded: {why}")),
        }
    }

    pub(super) fn end_film(&mut self, env: &dyn Jni) {
        if let Some(about) = self.films.recorder.end(Some(env)) {
            logf(b"film", about);
            self.films.listed_at = None;
            // (Back in the match after the connection was lost: the rest of it is another film.)
            self.films.matches = MatchRecorder::default();
        }
    }

    /// The game closes: what was recorded is written to its end.
    pub(super) fn finish_films(&mut self) {
        self.films.recorder.finish();
    }

    // ── Watching ───────────────────────────────────────────────────────────────────────────────

    /// Whether the game is in one now: nobody is judged there.
    /// Whether the user wants the checks on this server.
    pub(super) fn may_check(&self) -> bool {
        self.hypixel || self.servers.are_wanted() || self.on("general.anyServer")
    }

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
            // (Those that are written now can be watched when they are whole.)
            let open = self.films.recorder.open().clone();
            let (data, chosen) = (self.data_dir.clone(), self.chosen(storage::REPLAYS));
            let (tell, listed) = channel();
            let thread = std::thread::Builder::new().name("vigil-film-list".into());
            let work = move || tell.send(list(&storage::places(&data, &chosen, storage::REPLAYS.1), &open));
            // (Of one that hangs on a drive, there is no second.)
            if self.films.listing.is_none() && thread.spawn(work).is_ok() {
                self.films.listing = Some(listed);
            }
        }
        match self.films.listing.as_ref().map(Receiver::try_recv) {
            Some(Ok(list)) => (self.films.list, self.films.listing) = (list, None),
            Some(Err(TryRecvError::Disconnected)) => self.films.listing = None,
            _ => {}
        }
        FilmsInfo {
            supported: true,
            recording: self.films.recorder.active(),
            opening: self.films.opening.is_some(),
            leaves: self.presence.is_in_world(now) && !self.in_a_film(),
            problem: self.films.problem.clone(),
            list: self.films.list.clone(),
        }
    }

    pub(super) fn delete_a_film(&mut self, name: &str) -> bool {
        let Some(file) = self.film_called(name).filter(|f| !is_open(self.films.recorder.open(), f)) else {
            return false;
        };
        let gone = std::fs::remove_file(file).is_ok();
        if gone {
            self.films.list.retain(|f| f.file != name);
        }
        gone
    }

    /// Reads the film and starts its server; the game joins it with a later tick.
    pub(super) fn open_film(&mut self, name: &str) -> bool {
        if self.films.opening.is_some() {
            return false;
        }
        let (data, chosen, name) = (self.data_dir.clone(), self.chosen(storage::REPLAYS), name.to_string());
        self.films.problem.clear();
        // (The port is free again for the next one.)
        self.films.server = None;
        let (tell, opened) = channel();
        let thread = std::thread::Builder::new().name("vigil-film-open".into());
        if thread
            .spawn(move || {
                tell.send(find(&data, &chosen, &name).ok_or("the file is gone".into()).and_then(|f| open(&f)))
            })
            .is_ok()
        {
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
    if names::is_modern() {
        let done = super::super::modern::film::join(env, mc, address);
        env.pop_local_frame(Obj::NULL);
        return done;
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
