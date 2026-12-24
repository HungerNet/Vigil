//! What the window asks before it does something lasting: installing Vigil, replacing an older one, taking a new version, removing it
//! (docs/plans/INSTALLING.md).

use crate::install::{self, Installed, Places};
use crate::update::{self, Offer, Source};
use crate::view::{BOX, BUTTON_CLOSE, Check, Page};
use crate::{background, flow, logfile, paths};
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;

/// The left button: without the change.
pub const BUTTON_NOT: i32 = 3;
/// The right one: does it.
pub const BUTTON_DO: i32 = 4;

/// The places and names this works with: the product's, or a test's.
#[derive(Clone, Debug)]
pub struct Setting {
    pub places: Places,
    pub exe: PathBuf,
    pub version: String,
    /// The waiting Vigil's name (`background::NAME`).
    pub waiting: String,
    /// Where new versions come from. None: Vigil does not look for any, and does not speak of it. Without a key it says where to get one.
    pub source: Option<Source>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Install,
    Update,
    Remove,
    Told,
    /// Whether to connect to a game (docs/plans/ASK_FIRST.md).
    Game,
}

/// What the work in the background came to.
#[derive(Debug)]
enum Done {
    /// The program is in its place.
    Installed,
    /// Files that could not be removed.
    Removed(Vec<PathBuf>),
    Looked(Option<Offer>),
}

/// What the window does next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Next {
    /// Shows the page.
    Stay,
    /// Connects to the game, as this program.
    Connect,
    /// Starts the installed program and closes.
    Start(PathBuf),
    /// Opens the address in the browser and closes.
    Open(String),
    Close,
}

type Job = JoinHandle<Result<Done, String>>;

#[derive(Debug)]
pub struct Ask {
    setting: Setting,
    kind: Kind,
    pub page: Page,
    job: Option<Job>,
    offer: Option<Offer>,
}

const WAIT: Check =
    Check { label: "Connect by itself when the game starts", note: "Vigil then waits beside the clock.", on: true };
const LOOK: Check = Check {
    label: "Look for a new version every few hours",
    note: "Vigil asks GitHub. Nothing about you is sent.",
    on: true,
};

impl Ask {
    /// What a start without anything else asks. None: nothing, Vigil connects.
    pub fn at_start(setting: &Setting, installed: &Installed) -> Option<Ask> {
        let (headline, text, wait, action) = match installed {
            Installed::Nothing => (
                "Install Vigil?".to_string(),
                "You then find it in the Start menu. It needs no administrator rights, and you can remove it in Windows' list of apps.",
                true,
                "Install",
            ),
            Installed::Older(v) => (
                format!("Replace Vigil {v}?"),
                "This Vigil is newer than the installed one. Settings, records and history stay as they are.",
                install::starts_with_windows(&setting.places),
                "Replace",
            ),
            Installed::This | Installed::Same | Installed::Other(_) => return None,
        };
        let mut boxes = vec![Check { on: wait, ..WAIT }];
        if setting.source.is_some() {
            let on = *installed == Installed::Nothing || update::Memory::read(&setting.places.data).looks;
            boxes.push(Check { on, ..LOOK });
        }
        let page = Page {
            headline,
            text: text.to_string(),
            boxes,
            buttons: vec![(BUTTON_NOT, "Only this time"), (BUTTON_DO, action)],
            ..Page::default()
        };
        Some(Ask { setting: setting.clone(), kind: Kind::Install, page, job: None, offer: None })
    }

    /// `Vigil.exe --update`: looks at once.
    pub fn updating(setting: &Setting) -> Option<Ask> {
        let (source, version) = (setting.source.clone()?, setting.version.clone());
        let page = Page {
            headline: "New versions".to_string(),
            text: format!("This is Vigil {version}."),
            busy: "Looking for a new version".to_string(),
            ..Page::default()
        };
        let job = std::thread::spawn(move || update::look(&source, &version).map(Done::Looked));
        Some(Ask { setting: setting.clone(), kind: Kind::Update, page, job: Some(job), offer: None })
    }

    /// `Vigil.exe --uninstall`.
    pub fn removing(setting: &Setting) -> Ask {
        let page = Page {
            headline: "Remove Vigil?".to_string(),
            text: "The program goes, with its place in the Start menu and its start with Windows.".to_string(),
            boxes: vec![Check {
                label: "Delete settings, records and history too",
                note: "They cannot be brought back.",
                on: false,
            }],
            buttons: vec![(BUTTON_NOT, "Cancel"), (BUTTON_DO, "Remove")],
            removes: true,
            ..Page::default()
        };
        Ask { setting: setting.clone(), kind: Kind::Remove, page, job: None, offer: None }
    }

    /// A game was found, and the player wants to be asked.
    pub fn about(setting: &Setting, game: &flow::Found) -> Ask {
        let page = Page {
            headline: format!("{} is open", game.name),
            text: "Vigil is ready to connect. It can do that at any time while the game is open.".to_string(),
            boxes: vec![Check {
                label: "Ask before connecting",
                note: "Otherwise Vigil connects as soon as it finds a game.",
                on: true,
            }],
            buttons: vec![(BUTTON_NOT, "Not this time"), (BUTTON_DO, "Connect")],
            ..Page::default()
        };
        Ask { setting: setting.clone(), kind: Kind::Game, page, job: None, offer: None }
    }

    /// Whether this is the question about a game.
    pub fn is_about_a_game(&self) -> bool {
        self.kind == Kind::Game
    }

    /// Keeps what the box of the question says.
    fn keep_asking(&self) {
        let data = &self.setting.places.data;
        let (memory, asks) = (update::Memory::read(data), self.page.boxes.first().is_some_and(|b| b.on));
        if memory.asks != asks && (update::Memory { asks, ..memory }).write(data).is_err() {
            logfile::launcher("could not write launcher.json");
        }
    }

    /// A button or a box was clicked.
    pub fn clicked(&mut self, id: i32) -> Next {
        if self.job.is_some() {
            // Nothing is lost when the search or the download ends here; the rest takes a moment.
            return if id == BUTTON_CLOSE && self.kind == Kind::Update { Next::Close } else { Next::Stay };
        }
        if let Some(b) = usize::try_from(id - BOX).ok().and_then(|i| self.page.boxes.get_mut(i)) {
            b.on = !b.on;
            return Next::Stay;
        }
        if self.kind == Kind::Game && matches!(id, BUTTON_NOT | BUTTON_DO) {
            self.keep_asking();
            return if id == BUTTON_DO { Next::Connect } else { Next::Close };
        }
        match (id, self.kind) {
            (BUTTON_CLOSE, _) | (BUTTON_NOT, Kind::Remove | Kind::Update | Kind::Told) => Next::Close,
            (BUTTON_NOT, Kind::Install) => Next::Connect,
            (BUTTON_DO, Kind::Update) if self.by_hand().is_some() => Next::Open(self.by_hand().unwrap_or_default()),
            (BUTTON_DO, Kind::Install | Kind::Remove | Kind::Update) => {
                self.start();
                Next::Stay
            }
            _ => Next::Stay,
        }
    }

    /// The page with the new version, when Vigil may not install it by itself.
    fn by_hand(&self) -> Option<String> {
        let source = self.setting.source.as_ref().filter(|s| s.key.is_none())?;
        Some(source.page_of(self.offer.as_ref()?))
    }

    fn start(&mut self) {
        self.page.problem.clear();
        self.page.busy = match self.kind {
            Kind::Install => "Installing",
            Kind::Update => "Fetching the new version",
            Kind::Remove | Kind::Told | Kind::Game => "Removing",
        }
        .to_string();
        let on = |i: usize| self.page.boxes.get(i).is_some_and(|b| b.on);
        let (s, kind, offer, on) = (self.setting.clone(), self.kind, self.offer.clone(), [on(0), on(1)]);
        self.job = Some(std::thread::spawn(move || {
            logfile::init(s.places.data.join("logs"));
            match kind {
                Kind::Update => {
                    let (Some(offer), Some(source)) = (offer, &s.source) else { return Ok(Done::Looked(None)) };
                    let bytes = update::fetch(source, &offer, &mut |_| true)?;
                    install::update(&s.places, &bytes, &offer.version)?;
                    end_the_old_one(&s);
                    Ok(Done::Installed)
                }
                Kind::Game => Err("Nothing to do.".to_string()),
                Kind::Remove | Kind::Told => {
                    if !background::stop(&s.waiting) {
                        return Err("The Vigil beside the clock does not end. Quit it there and try again.".to_string());
                    }
                    Ok(Done::Removed(install::uninstall(&s.places, &s.exe, on[0])))
                }
                Kind::Install => {
                    // Settings beside this file, from before Vigil had a folder for them: the installed copy does not look here.
                    let beside = s.exe.parent().map(|p| p.join("vigil")).unwrap_or_default();
                    paths::migrate_legacy_data(&beside, &s.places.data);
                    install::install(&s.places, &s.exe, &s.version, on[0])?;
                    end_the_old_one(&s);
                    if s.source.is_some() {
                        let memory = update::Memory { looks: on[1], ..update::Memory::read(&s.places.data) };
                        if memory.write(&s.places.data).is_err() {
                            logfile::launcher("could not write launcher.json");
                        }
                    }
                    Ok(Done::Installed)
                }
            }
        }));
    }

    /// Once a frame: whether the work is done.
    pub fn poll(&mut self) -> Next {
        if !self.job.as_ref().is_some_and(JoinHandle::is_finished) {
            return Next::Stay;
        }
        let done = self.job.take().and_then(|j| j.join().ok());
        self.page.busy.clear();
        match done {
            Some(Ok(Done::Looked(offer))) => {
                let signed = self.setting.source.as_ref().is_some_and(|s| s.key.is_some());
                self.page = match &offer {
                    None => Page {
                        headline: "Vigil is up to date".to_string(),
                        text: self.page.text.clone(),
                        buttons: vec![(BUTTON_CLOSE, "Close")],
                        ..Page::default()
                    },
                    Some(o) => new_version(o, signed),
                };
                self.offer = offer;
                Next::Stay
            }
            Some(Ok(Done::Removed(left))) => {
                let data = &self.setting.places.data;
                self.page = removed(data, data.join("config.json").exists(), &left);
                self.kind = Kind::Told;
                Next::Stay
            }
            Some(Ok(Done::Installed)) => Next::Start(self.setting.places.exe()),
            Some(Err(why)) => {
                self.page.problem = why;
                if self.page.buttons.is_empty() {
                    self.page.buttons = vec![(BUTTON_CLOSE, "Close")];
                }
                Next::Stay
            }
            None => {
                self.page.problem = "Vigil hit an internal error.".to_string();
                Next::Stay
            }
        }
    }
}

/// The new one starts when the window closes. Only after the new program is in its place: a failure before that leaves everything running.
fn end_the_old_one(s: &Setting) {
    if !background::stop(&s.waiting) {
        logfile::launcher(
            "the waiting Vigil of the old version did not end; it is replaced with the next start of Windows",
        );
    }
}

fn new_version(offer: &Offer, signed: bool) -> Page {
    let (text, action) = if signed {
        ("A running game keeps its Vigil until it is started again.", "Update")
    } else {
        (
            "Download it and start it. It then offers to replace this Vigil. Settings, records and history stay as they are.",
            "Open page",
        )
    };
    Page {
        headline: format!("Vigil {} is available", offer.version),
        text: text.to_string(),
        lines: offer.news.clone(),
        buttons: vec![(BUTTON_NOT, "Not now"), (BUTTON_DO, action)],
        ..Page::default()
    }
}

/// The last page. `kept`: the data is still there; `left`: what could not be removed.
fn removed(data: &Path, kept: bool, left: &[PathBuf]) -> Page {
    let mut text = Vec::new();
    if kept {
        text.push(format!("Settings, records and history are still in {}.", data.display()));
    }
    if !left.is_empty() {
        let names: Vec<String> = left.iter().map(|p| p.display().to_string()).collect();
        text.push(format!(
            "Something still uses {}, probably the running game. Delete it when the game is closed.",
            names.join(" and ")
        ));
    }
    Page {
        headline: "Vigil is removed".to_string(),
        text: text.join(" "),
        buttons: vec![(BUTTON_CLOSE, "Close")],
        ..Page::default()
    }
}

/// Every page, for the instruments that look at them (`vigil-launcher-harness --render`).
pub fn samples() -> Vec<(&'static str, Page)> {
    let user = PathBuf::from(r"C:\Users\A player with a name\AppData\Local");
    let places = Places {
        program: user.join(r"Programs\Vigil"),
        start_menu: user.join("Start Menu"),
        registry: install::Registry::Memory(Default::default()),
        data: user.join("Vigil"),
    };
    let source = Some(Source { releases: String::new(), key: Some([0; 64]) });
    let setting =
        Setting { places, exe: user.join("Vigil.exe"), version: "1.0".into(), waiting: String::new(), source };
    let without = Setting { source: None, ..setting.clone() };
    let page = |ask: Option<Ask>| ask.map(|a| a.page).unwrap_or_default();
    let install = page(Ask::at_start(&setting, &Installed::Nothing));
    let locked = "The installed Vigil could not be replaced. Quit Vigil beside the clock and try again.";
    vec![
        ("page-installing", Page { busy: "Installing".into(), ..install.clone() }),
        ("page-install", install),
        ("page-install-without-updates", page(Ask::at_start(&without, &Installed::Nothing))),
        ("page-update-by-hand", new_version(&Offer { version: "1.0-dev.40".into(), ..Offer::default() }, false)),
        ("page-update", new_version(&Offer { version: "1.0-dev.38".into(), news: vec![
                "A first start in four steps, with a sample alert to try".into(),
                "Fixed: the game could crash when another tool, such as an overlay, also listened to the game's input".into(),
                "Fixed: letters from other alphabets typed in chat no longer arrive as question marks".into(),
                "The settings that few people need have a section of their own".into(),
                "This does not fit".into(),
            ], ..Offer::default() }, true)),
        (
            "page-replace-failed",
            Page { problem: locked.into(), ..page(Ask::at_start(&setting, &Installed::Older("1.0-dev.36".into()))) },
        ),
        ("page-ask-first", Ask::about(&setting, &flow::Found { pid: 1, name: "Lunar Client 1.21.11".into() }).page),
        ("page-remove", Ask::removing(&setting).page),
        ("page-removed", removed(&user.join("Vigil"), true, &[])),
        ("page-removed-in-use", removed(&user.join("Vigil"), true, &[user.join(r"Vigil\runtime")])),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install::Registry;
    use std::time::Duration;

    fn setting(name: &str) -> (PathBuf, Setting) {
        let root = std::env::temp_dir().join(format!("vigil-ask-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let exe = root.join("downloads/Vigil.exe");
        std::fs::create_dir_all(root.join("downloads/vigil")).unwrap();
        std::fs::write(&exe, b"a Vigil").unwrap();
        std::fs::write(root.join("downloads/vigil/config.json"), b"{\"old\": 1}").unwrap();
        let places = Places {
            program: root.join("Programs/Vigil"),
            start_menu: root.join("Start Menu"),
            registry: Registry::Memory(Default::default()),
            data: root.join("Vigil"),
        };
        let waiting = format!("Vigil-Background-ask-test-{}-{name}", std::process::id());
        (root, Setting { places, exe, version: "1.0-dev.40".into(), waiting, source: None })
    }

    fn finish(ask: &mut Ask) -> Next {
        assert_eq!(ask.clicked(BUTTON_DO), Next::Stay);
        assert!(!ask.page.busy.is_empty());
        assert_eq!(ask.clicked(BUTTON_NOT), Next::Stay, "nothing can be clicked while it works");
        while ask.job.as_ref().is_some_and(|j| !j.is_finished()) {
            std::thread::sleep(Duration::from_millis(5));
        }
        let next = ask.poll();
        assert!(ask.page.busy.is_empty());
        next
    }

    #[test]
    fn asked_only_when_there_is_something_to_ask() {
        let (root, s) = setting("when");
        for quiet in [Installed::This, Installed::Same, Installed::Other("1.0-dev.99".into())] {
            assert!(Ask::at_start(&s, &quiet).is_none());
        }
        let mut ask = Ask::at_start(&s, &Installed::Nothing).unwrap();
        assert_eq!(ask.clicked(BUTTON_NOT), Next::Connect);
        assert_eq!(ask.clicked(BUTTON_CLOSE), Next::Close);
        // Who chose not to have it waiting is not asked to change that.
        let older = Ask::at_start(&s, &Installed::Older("1.0-dev.37".into())).unwrap();
        assert_eq!((older.page.headline.as_str(), older.page.boxes[0].on), ("Replace Vigil 1.0-dev.37?", false));
        assert!(!s.places.program.exists());
        // New versions are spoken of only when there is a way to get them.
        assert_eq!(ask.page.boxes.len(), 1);
        assert!(Ask::updating(&s).is_none());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_choice_to_look_for_new_versions_is_kept() {
        let (root, mut s) = setting("look");
        s.source = Some(Source { releases: String::new(), key: None });
        for looks in [true, false] {
            let mut ask = Ask::at_start(&s, &Installed::Nothing).unwrap();
            assert!(ask.page.boxes[1].on);
            if !looks {
                ask.clicked(BOX + 1);
            }
            finish(&mut ask);
            assert_eq!(update::Memory::read(&s.places.data).looks, looks);
            let again = Ask::at_start(&s, &Installed::Older("1".into())).unwrap();
            assert_eq!(again.page.boxes[1].on, looks);
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn whether_to_connect_to_a_game() {
        let (root, s) = setting("game");
        let game = flow::Found { pid: 7, name: "Minecraft 26.4.1".into() };
        update::Memory { asks: true, looks: true, told: "2".into(), ..update::Memory::default() }
            .write(&s.places.data)
            .unwrap();
        let mut ask = Ask::about(&s, &game);
        assert_eq!(ask.page.headline, "Minecraft 26.4.1 is open");
        assert!(ask.is_about_a_game() && ask.poll() == Next::Stay);
        assert_eq!(ask.clicked(BUTTON_NOT), Next::Close);
        assert_eq!(ask.clicked(BUTTON_CLOSE), Next::Close);
        assert_eq!(ask.clicked(BUTTON_DO), Next::Connect);
        assert!(update::Memory::read(&s.places.data).asks);
        assert_eq!(ask.clicked(BOX), Next::Stay);
        assert!(update::Memory::read(&s.places.data).asks, "only with an answer");
        assert_eq!(ask.clicked(BUTTON_DO), Next::Connect);
        let memory = update::Memory::read(&s.places.data);
        assert!(!memory.asks && memory.looks && memory.told == "2", "the rest stays as it was");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn without_a_key_the_page_with_the_new_version_is_opened() {
        let (root, mut s) = setting("by-hand");
        for (key, next) in [(None, Next::Open("a/tag/2.0".into())), (Some([0; 64]), Next::Stay)] {
            s.source = Some(Source { releases: "a".into(), key });
            let offer = Offer { version: "2.0".into(), ..Offer::default() };
            let page = new_version(&offer, key.is_some());
            let mut ask = Ask { setting: s.clone(), kind: Kind::Update, page, job: None, offer: Some(offer) };
            assert_eq!(ask.clicked(BUTTON_DO), next);
            assert_eq!(ask.job.is_some(), key.is_some(), "only with a key something is fetched");
            // (It writes its log into the folder that is removed below.)
            if let Some(job) = ask.job {
                let _ = job.join();
            }
        }
        assert!(!s.places.program.exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn installing_then_removing() {
        let (root, s) = setting("whole");
        let mut ask = Ask::at_start(&s, &Installed::Nothing).unwrap();
        ask.clicked(BOX);
        ask.clicked(BOX);
        assert_eq!(finish(&mut ask), Next::Start(s.places.exe()));
        assert_eq!(std::fs::read(s.places.exe()).unwrap(), b"a Vigil");
        assert!(install::starts_with_windows(&s.places));
        assert_eq!(std::fs::read(s.places.data.join("config.json")).unwrap(), b"{\"old\": 1}", "carried over");

        let mut ask = Ask::removing(&s);
        assert_eq!(ask.clicked(BUTTON_NOT), Next::Close);
        assert_eq!(finish(&mut ask), Next::Stay);
        assert_eq!(ask.page.headline, "Vigil is removed");
        assert!(ask.page.text.contains(&s.places.data.display().to_string()));
        assert!(!s.places.program.exists() && !install::starts_with_windows(&s.places));
        assert_eq!(ask.clicked(BUTTON_CLOSE), Next::Close);

        let mut ask = Ask::removing(&s);
        ask.clicked(BOX);
        finish(&mut ask);
        assert_eq!(ask.page.text, "");
        assert!(!s.places.data.join("config.json").exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_failure_is_said_and_can_be_tried_again() {
        let (root, s) = setting("failure");
        std::fs::write(root.join("Programs"), b"a file where the folder goes").unwrap();
        let mut ask = Ask::at_start(&s, &Installed::Nothing).unwrap();
        assert_eq!(finish(&mut ask), Next::Stay);
        assert!(ask.page.problem.starts_with("Vigil could not write to"), "{}", ask.page.problem);
        std::fs::remove_file(root.join("Programs")).unwrap();
        assert_eq!(finish(&mut ask), Next::Start(s.places.exe()));
        assert_eq!(ask.page.problem, "");
        std::fs::remove_dir_all(root).unwrap();
    }
}
