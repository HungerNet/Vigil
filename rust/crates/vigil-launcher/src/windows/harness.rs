//! vigil-launcher-harness — the launcher's harness: its frames, its work and its judgements as files.
//! tools/ci/launcher_parity.py compares them with the frozen references (tests/fixtures/launcher-reference), which the C++
//! launcher's harness wrote; the command line and the outputs keep that form.
//!
//!   --about                                  "<version> <build>"
//!   --render <scenes.json> --out <dir> (--fonts <dir> | --fonts-exe <Vigil.exe>) [--scales 1,1.5] [--time N] [--soft|--both]
//!        every scene at every scale, offscreen: <out>/<scene>@<scale>.rgba (bottom-up rows),
//!        <out>/probes.txt (size, buttons, the message's wrapped lines), and the pages that ask something (`ask::samples`)
//!        with <out>/pages.txt; --time N draws each frame N more
//!        times and writes <out>/timing.txt (microseconds per frame). Exit 77 without framebuffer objects.
//!        --soft: in memory, without a graphics card; --both: in memory and on the graphics card, which must come close
//!        (<out>/<scene>@<scale>.card.rgba where it does not; exit 1).
//!        --fonts-exe takes the four faces from an executable's resources (RCDATA 201–204) with the
//!        product's reader — the instruments pass Vigil.exe, so the frames use the fonts it ships;
//!        --fonts names a folder of the four Inter files instead (assets/fonts).
//!   --menu-window <times> [--fonts <dir> | --fonts-exe <Vigil.exe>] [--hold ms]
//!        opens the menu of the icon this often outside of the screen, uses it with the mouse and the keys, and looks whether it
//!        gives everything back; with --hold once on the screen, for a picture
//!   --flow --work <dir> --embedded <file|none> --pid <n> [--inject-timeout ms] [--online-timeout ms]
//!          [--quit-after ms] --out <transcript>
//!        the launcher's real worker in <work>, looking only at <pid>'s windows
//!   --background <name> --work <dir> --embedded <file> --pids <file> --out <file> [--tick ms]
//!        the Vigil that waits beside the clock, without its icon, looking only at the processes in <pids> (read again
//!        and again): writes "status …" when it changes and "note <title> | <text>", until `--stop <name>`. Exit 3 when one
//!        of this name waits already
//!        [--releases <address> --key <hex>]   and looks for a new version there, if <work>/data/launcher.json says so
//!   --stop <name>                            ends it; exit 1 if it goes on
//!   --update <address> --key <hex> --version <v> --program <dir>
//!        looks for a version newer than <v>, and puts it into the place of <dir>/Vigil.exe; prints what came of it
//!   --score <corpus> --out <file>            each "<class>\t<title>" line scored as the game window
//!   --make-link <lnk> <target> <description> a shell shortcut (the pinned-taskbar scenarios)

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use vigil_formats::json::{self, Value};
use vigil_launcher::flow::{self, Env, Progress, Shared, StepState};
use vigil_launcher::install::{self, Places, Registry};
use vigil_launcher::menu::{self, Item, Menu};
use vigil_launcher::sys::tray_menu;
use vigil_launcher::update::{self, Regular, Source};
use vigil_launcher::{background, sha256, sys, view};
use vigil_ui::font::{Fonts, type_};
use vigil_ui::gfx::Renderer;
use vigil_ui::stage::{Place, Stage};

fn text(v: &Value) -> String {
    String::from_utf8_lossy(v.as_bytes()).into_owned()
}

fn state_of(s: &str) -> StepState {
    match s {
        "active" => StepState::Active,
        "done" => StepState::Done,
        "failed" => StepState::Failed,
        _ => StepState::Pending,
    }
}

fn name_of(s: StepState) -> &'static str {
    match s {
        StepState::Active => "active",
        StepState::Done => "done",
        StepState::Failed => "failed",
        StepState::Pending => "pending",
    }
}

// ── --render ─────────────────────────────────────────────────────────────────────────────────

fn load_fonts(dir: &Path) -> bool {
    let names = ["Inter-Regular.ttf", "Inter-Medium.ttf", "Inter-SemiBold.ttf", "InterDisplay-SemiBold.ttf"];
    let mut faces: [&'static [u8]; 4] = [&[]; 4];
    for (slot, name) in faces.iter_mut().zip(names) {
        match std::fs::read(dir.join(name)) {
            Ok(b) => *slot = Box::leak(b.into_boxed_slice()),
            Err(e) => {
                eprintln!("{}: {e}", dir.join(name).display());
                return false;
            }
        }
    }
    vigil_ui::font::set_font_data(faces);
    true
}

fn take_fonts(dir: Option<&Path>, exe: Option<&Path>) -> Result<(), i32> {
    if let Some(exe) = exe {
        // The fonts the product carries: Vigil.exe's RCDATA 201–204, through the product's own reader.
        let module = sys::load_resources_of(exe);
        let faces = vigil_launcher::fonts_of(module);
        if module == 0 || faces.iter().any(|f| f.is_empty()) {
            eprintln!("{}: no fonts in its resources", exe.display());
            return Err(1);
        }
        vigil_ui::font::set_font_data(faces);
    } else if let Some(dir) = dir {
        if !load_fonts(dir) {
            return Err(1);
        }
    } else {
        eprintln!("--render needs --fonts <dir> (assets/fonts) or --fonts-exe <Vigil.exe>");
        return Err(2);
    }
    Ok(())
}

extern "system" fn hidden_proc(h: sys::Handle, m: u32, w: usize, l: isize) -> isize {
    sys::DefWindowProcW(h, m, w, l)
}

/// One picture of the window: written to `out_dir`, its buttons to a text, and, if wanted, how long a frame takes.
struct Picture<'a> {
    name: &'a str,
    out_dir: &'a Path,
    size: (i32, i32),
    scale: f32,
    card: bool,
    time_n: u32,
}

type Draw<'a> = &'a mut dyn FnMut(&mut Renderer, &mut Fonts) -> Vec<view::ButtonHit>;

impl Picture<'_> {
    /// 1 when the graphics card's picture is not close to the one drawn in memory.
    fn take(
        &mut self,
        stage: &mut Stage,
        renderer: &mut Renderer,
        fonts: &mut Fonts,
        draw: Draw,
        probes: &mut String,
        timing: &mut String,
    ) -> i32 {
        let (name, (pw, ph), mut far) = (self.name, self.size, 0);
        let mut frame = |renderer: &mut Renderer, fonts: &mut Fonts| {
            stage.clear();
            renderer.begin(pw, ph, self.scale, false);
            fonts.set_scale(self.scale);
            let b = draw(renderer, fonts);
            renderer.end();
            b
        };
        let buttons = frame(renderer, fonts);
        if self.time_n > 0 {
            let a = Instant::now();
            for _ in 0..self.time_n {
                frame(renderer, fonts);
            }
            if self.card {
                vigil_ui::sys::glFinish();
            }
            timing.push_str(&format!("{name} {:.2}\n", a.elapsed().as_secs_f64() * 1e6 / f64::from(self.time_n)));
        }
        let picture = stage.picture();
        let _ = std::fs::write(self.out_dir.join(format!("{name}.rgba")), &picture.rgba);
        if let (Some((false, how)), Some(card)) = (picture.verdict(), &picture.card) {
            eprintln!("{name}: {how}");
            let _ = std::fs::write(self.out_dir.join(format!("{name}.card.rgba")), card);
            far = 1;
        }
        probes.push_str(&format!("scene {name} {pw}x{ph}\n"));
        for b in &buttons {
            probes.push_str(&format!("  button {} {:.3} {:.3} {:.3} {:.3}\n", b.id, b.rc.x, b.rc.y, b.rc.w, b.rc.h));
        }
        far
    }
}

fn render(
    scenes_path: &Path,
    out_dir: &Path,
    scales_arg: &str,
    time_n: u32,
    fonts_dir: Option<&Path>,
    fonts_exe: Option<&Path>,
    place: Place,
) -> i32 {
    let doc = match std::fs::read(scenes_path).ok().and_then(|b| json::parse(&b).ok()) {
        Some(d) if d.get("scenes").is_array() => d,
        _ => {
            eprintln!("{}: not a scenes document", scenes_path.display());
            return 1;
        }
    };
    if let Err(code) = take_fonts(fonts_dir, fonts_exe) {
        return code;
    }
    vigil_ui::sys::limit_memory(1024);
    let version = text(doc.get("version"));
    let scales: Vec<&str> = scales_arg.split(',').filter(|s| !s.is_empty()).collect();
    // The window whose OpenGL context the graphics card draws with.
    let window = place.card().then(|| {
        let hwnd = sys::create_launcher_window(hidden_proc, 0, "Vigil launcher harness", 0, 0, 16, 16);
        let dc = sys::GetDC(hwnd);
        (hwnd, dc, sys::gl_context(dc))
    });
    if let Some((_, _, rc)) = window {
        if rc == 0 {
            eprintln!("no OpenGL context");
            return 77;
        }
        vigil_ui::sys::ext_load();
        println!(
            "renderer {} | {} | {}",
            vigil_ui::sys::get_string(vigil_ui::sys::VENDOR),
            vigil_ui::sys::get_string(vigil_ui::sys::RENDERER),
            vigil_ui::sys::get_string(vigil_ui::sys::VERSION)
        );
    }
    let Some(mut stage) = Stage::new(place, 16, 16) else {
        eprintln!("no framebuffer objects");
        return 77;
    };
    vigil_ui::theme::set_theme(0, 0, &vigil_ui::theme::CustomTheme::default(), false);
    let mut renderer = Renderer::with_backend(Stage::backend(place, stage.soft()));
    let mut fonts = Fonts::new();
    let _ = std::fs::create_dir_all(out_dir);
    let (mut probes, mut pages) = (String::new(), String::new());
    let mut timing = String::new();
    let mut far = 0;
    for scale_text in &scales {
        let scale: f32 = scale_text.parse().unwrap_or(0.0);
        let pw = (view::W as f32 * scale) as i32;
        let ph = (view::H as f32 * scale) as i32;
        stage.resize(pw, ph);
        for sc in doc.get("scenes").items() {
            let mut snap = Progress::default();
            for (i, st) in sc.get("steps").items().iter().take(4).enumerate() {
                snap.steps[i].state = state_of(&text(st.at(0)));
                snap.steps[i].detail = text(st.at(1));
                snap.steps[i].changed_at = st.at(2).as_number();
            }
            snap.finished = sc.get("finished").as_bool();
            snap.success = sc.get("success").as_bool();
            snap.headline = text(sc.get("headline"));
            snap.message = text(sc.get("message"));
            snap.finished_at = sc.get("finishedAt").as_number();
            let now = sc.get("now").as_number();
            let opened_at = sc.get("openedAt").as_number();
            let mx = sc.get("mouse").at(0).as_number_or(-1.0) as f32;
            let my = sc.get("mouse").at(1).as_number_or(-1.0) as f32;
            let name = format!("{}@{}", text(sc.get("name")), scale_text);
            let mut draw =
                |r: &mut Renderer, f: &mut Fonts| view::draw_frame(r, f, &snap, now, opened_at, mx, my, &version);
            let mut picture = Picture { name: &name, out_dir, size: (pw, ph), scale, card: place.card(), time_n };
            far += picture.take(&mut stage, &mut renderer, &mut fonts, &mut draw, &mut probes, &mut timing);
            if snap.finished {
                for line in fonts.wrap(&type_::SMALL, &snap.message, view::message_width(snap.success)) {
                    probes.push_str(&format!("  wrap {line}\n"));
                }
            }
        }
        for (name, page) in vigil_launcher::ask::samples() {
            let name = format!("{name}@{scale_text}");
            let mut draw =
                |r: &mut Renderer, f: &mut Fonts| view::draw_page(r, f, &page, 1.0, 0.0, (400.0, 300.0), &version);
            let mut picture = Picture { name: &name, out_dir, size: (pw, ph), scale, card: place.card(), time_n };
            far += picture.take(&mut stage, &mut renderer, &mut fonts, &mut draw, &mut pages, &mut timing);
        }
    }
    for scale_text in &scales {
        let scale: f32 = scale_text.parse().unwrap_or(0.0);
        fonts.set_scale(scale);
        let menu = Menu::new(menu::sample(), &mut fonts);
        let size = ((menu.size.0 * scale).ceil() as i32, (menu.size.1 * scale).ceil() as i32);
        stage.resize(size.0, size.1);
        for (name, picked, border) in
            [("menu", None, false), ("menu-line", Some(2), false), ("menu-switch", Some(4), true)]
        {
            let name = format!("{name}@{scale_text}");
            let mut draw = |r: &mut Renderer, f: &mut Fonts| {
                menu.draw(r, f, picked, border);
                Vec::new()
            };
            let mut picture = Picture { name: &name, out_dir, size, scale, card: place.card(), time_n: 0 };
            far += picture.take(&mut stage, &mut renderer, &mut fonts, &mut draw, &mut pages, &mut timing);
        }
    }
    let _ = std::fs::write(out_dir.join("pages.txt"), pages);
    let _ = std::fs::write(out_dir.join("probes.txt"), probes);
    if time_n > 0 {
        let _ = std::fs::write(out_dir.join("timing.txt"), timing);
    }
    fonts.release_graphics(&mut renderer);
    renderer.release_resources();
    stage.close();
    if let Some((hwnd, dc, rc)) = window {
        sys::wglMakeCurrent(0, 0);
        sys::wglDeleteContext(rc);
        sys::ReleaseDC(hwnd, dc);
        sys::DestroyWindow(hwnd);
    }
    i32::from(far > 0)
}

// ── --menu-window ──────────────────────────────────────────────────────────────────────────────

thread_local! {
    static CHOSEN: std::cell::RefCell<Vec<u32>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Switches what was chosen, as the icon's program does.
fn chosen(id: u32) -> Vec<Item> {
    let all = CHOSEN.with_borrow_mut(|c| {
        c.push(id);
        c.clone()
    });
    let mut items = menu::sample();
    for item in &mut items {
        let times = all.iter().filter(|&&id| id == item.id).count();
        item.switch = item.switch.map(|on| on != (times % 2 == 1));
    }
    items
}

fn menu_window(times: u32, hold: u32) -> i32 {
    let (key_down, moved, released, left): (u32, u32, u32, u32) =
        (sys::WM_KEYDOWN, sys::WM_MOUSEMOVE, sys::WM_LBUTTONUP, 0x02A3);
    const AWAY: (i32, i32, i32, i32) = (-8000, -8000, -6000, -6000);
    vigil_ui::sys::limit_memory(512);
    sys::set_per_monitor_v2();
    if hold > 0 {
        let (_, _, right, bottom) = sys::work_area();
        let shown = tray_menu::show(menu::sample(), (right - 200, bottom + 20), chosen, Some(sys::work_area()));
        tray_menu::tell(key_down, 0x28, 0);
        let start = Instant::now();
        while shown && start.elapsed() < Duration::from_millis(hold.into()) {
            sys::pump_messages();
            std::thread::sleep(Duration::from_millis(10));
        }
        tray_menu::close();
        return i32::from(!shown);
    }
    let scale = sys::GetDpiForSystem() as f32 / 96.0;
    // "Connect by itself" is the second line that can be chosen.
    let at = |line: f32| (((78.0 + 30.0 * line) * scale) as isize) << 16 | (60.0 * scale) as isize;
    let mut wrong = Vec::new();
    let mut check = |what: &str, ok: bool| {
        if !ok && !wrong.contains(&what.to_string()) {
            wrong.push(what.to_string());
        }
    };
    let mut before = ((0, 0), 0);
    for i in 0..times {
        if i == times / 4 {
            before = (tray_menu::objects(), vigil_ui::sys::peak_memory_mb());
        }
        CHOSEN.with_borrow_mut(Vec::clear);
        check("it opens", tray_menu::show(menu::sample(), (-7000, -7000), chosen, Some(AWAY)) && tray_menu::is_open());
        sys::pump_messages();
        tray_menu::tell(moved, 0, at(1.0));
        tray_menu::tell(released, 0, at(1.0));
        check("a switch leaves it open", tray_menu::is_open());
        tray_menu::tell(left, 0, 0);
        for key in [0x28, 0x28, 0x28, 0x20] {
            tray_menu::tell(key_down, key, 0); // Down three times, and the space bar: "Ask before connecting".
        }
        check("the keys switch too", CHOSEN.with_borrow(|c| *c == [2, 3]));
        tray_menu::tell(released, 0, at(-2.0));
        check("the status does nothing", tray_menu::is_open() && CHOSEN.with_borrow(|c| c.len() == 2));
        match i % 3 {
            0 => tray_menu::tell(key_down, 0x1B, 0),
            1 => {
                tray_menu::tell(key_down, 0x23, 0);
                tray_menu::tell(key_down, 0x0D, 0);
                check("the last line was chosen", CHOSEN.with_borrow(|c| *c == [2, 3, 8]));
            }
            _ => tray_menu::update(menu::sample()[..4].to_vec()),
        }
        check("it closes", !tray_menu::is_open());
        sys::pump_messages();
    }
    let after = (tray_menu::objects(), vigil_ui::sys::peak_memory_mb());
    println!(
        "opened {times} times; objects {:?} -> {:?}; at most {} MB, before {} MB",
        before.0, after.0, after.1, before.1
    );
    check("it gives its objects back", after.0.0 <= before.0.0 + 2 && after.0.1 <= before.0.1 + 2);
    check("it gives its memory back", after.1 <= before.1 + 4);
    for what in &wrong {
        println!("WRONG: {what}");
    }
    i32::from(!wrong.is_empty())
}

// ── --flow ───────────────────────────────────────────────────────────────────────────────────

fn replace_all(s: &str, from: &str, to: &str) -> String {
    if from.is_empty() { s.to_string() } else { s.replace(from, to) }
}

fn read_link(lnk: &Path) -> Option<(String, String)> {
    let mut link = sys::ShellLink::new().ok()?;
    link.load(lnk, sys::STGM_READ).ok()?;
    let target = link.path().ok()?;
    let desc = link.description().ok()?;
    Some((sys::narrow(&target), sys::narrow(&desc)))
}

fn make_link(lnk: &Path, target: &Path, description: &str) -> i32 {
    sys::co_initialize();
    let ok = sys::ShellLink::new().and_then(|mut l| {
        l.set_path(target)?;
        l.set_description(&description.encode_utf16().collect::<Vec<u16>>())?;
        l.save(lnk)
    });
    sys::CoUninitialize();
    if ok.is_ok() { 0 } else { 1 }
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let p = e.path();
        match e.file_type() {
            Ok(t) if t.is_dir() => walk(&p, out),
            Ok(t) if t.is_file() => out.push(p),
            _ => {}
        }
    }
}

/// What the launcher works with in the folder `work`. `embedded`: the file that takes the runtime's place, or "none".
fn env_of(work: &Path, embedded: &str, pid: u32, inject: u32, online: u32) -> Option<Env> {
    let embedded: &'static [u8] = if embedded == "none" {
        &[]
    } else {
        let Ok(bytes) = std::fs::read(embedded) else {
            eprintln!("cannot read {embedded}");
            return None;
        };
        Box::leak(bytes.into_boxed_slice())
    };
    Some(Env {
        data_dir: work.join("data"),
        runtime_dir: work.join("data").join("runtime"),
        exe_path: work.join("exe").join("Vigil.exe"),
        pinned_dir: work.join("pinned"),
        embedded: (!embedded.is_empty()).then_some(embedded),
        version: vigil_launcher::VERSION.to_string(),
        build: vigil_launcher::BUILD_ID.to_string(),
        only_pid: pid,
        inject_timeout_ms: inject,
        online_timeout_ms: online,
        waits: false,
        asks: flow::Asks::Never,
    })
}

/// Where a test's updates come from; the key "none" for a Vigil without one.
fn source_of(releases: Option<String>, key: Option<String>) -> Option<Source> {
    let (releases, key) = (releases?, key?);
    let key = if key == "none" { None } else { Some(update::from_hex(&key)?) };
    Some(Source { releases, key })
}

/// Exit 0: updated; 3: nothing newer; 1: refused or failed.
fn run_update(source: &Source, version: &str, program: &Path) -> i32 {
    let places = Places {
        program: program.to_path_buf(),
        start_menu: program.join("Start Menu"),
        registry: Registry::Memory(Default::default()),
        data: program.join("data"),
    };
    let done = update::look(source, version).and_then(|offer| {
        let Some(offer) = offer else { return Ok(None) };
        let bytes = update::fetch(source, &offer, &mut |_| true)?;
        install::update(&places, &bytes, &offer.version).map(|()| Some(offer))
    });
    let (said, code) = match done {
        Ok(Some(offer)) => (format!("updated to {}: {}", offer.version, offer.news.join(" / ")), 0),
        Ok(None) => ("nothing newer".to_string(), 3),
        Err(why) => (why, 1),
    };
    println!("{said}");
    code
}

/// The question without its window: the answer, "yes" or "no", comes from a file.
fn run_question(mut env: Env, answer: &Path) -> i32 {
    env.asks = flow::Asks::Always;
    flow::start_clock();
    let (g, quit) = (Shared::default(), AtomicBool::new(false));
    let pid = env.only_pid;
    let front = vigil_handshake::sys::create_event(&background::question_name(pid));
    std::thread::scope(|s| {
        let work = s.spawn(|| flow::work_guarded(&env, &g, &quit));
        while !work.is_finished() {
            match std::fs::read_to_string(answer).unwrap_or_default().trim() {
                "yes" => g.lock().yes = true,
                "no" => quit.store(true, Ordering::SeqCst),
                _ if vigil_handshake::sys::is_set(&front) => {
                    let _ = std::fs::write(answer.with_extension("front"), b"");
                }
                _ => {}
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    });
    i32::from(!g.lock().success)
}

fn run_background(
    name: &str,
    env: Env,
    regular: Option<Regular>,
    asker: Option<background::Asker>,
    pids: &Path,
    tick: u32,
    out_path: &Path,
) -> i32 {
    use std::io::Write;
    let Some(claim) = background::claim(name) else { return 3 };
    let Ok(mut out) = std::fs::File::create(out_path) else { return 2 };
    let mut background = background::Background::new(env, Some(Vec::new()), regular);
    background.asker = asker;
    let mut said = String::new();
    while !claim.is_over() {
        let text = std::fs::read_to_string(pids).unwrap_or_default();
        background.look_only_at(text.split_whitespace().filter_map(|p| p.parse().ok()).collect());
        if let Some(note) = background.tick() {
            let _ = writeln!(out, "note {} | {}", note.title, note.text);
        }
        if pids.with_extension("click").exists() && background.show_question() {
            let _ = std::fs::remove_file(pids.with_extension("click"));
        }
        let status = background.status();
        if status != said {
            let _ = writeln!(out, "status {status}");
            said = status;
        }
        std::thread::sleep(Duration::from_millis(u64::from(tick)));
    }
    0
}

fn run_flow(work: &Path, env: Env, quit_after: u32, out_path: &Path) -> i32 {
    let embedded = env.embedded.unwrap_or_default();
    flow::start_clock();
    let g = Shared::default();
    let quit = AtomicBool::new(false);
    std::thread::scope(|s| {
        s.spawn(|| flow::work_guarded(&env, &g, &quit));
        if quit_after > 0 {
            let start = Instant::now();
            while start.elapsed() < Duration::from_millis(u64::from(quit_after)) {
                if g.lock().finished {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            quit.store(true, Ordering::SeqCst);
        }
    });

    let embedded_sha = if embedded.is_empty() { String::new() } else { sha256::hex(embedded) };
    let work_text = work.to_string_lossy().into_owned();
    let mask = |s: &str| {
        let s = replace_all(s, &work_text, "<work>");
        let s = replace_all(&s, vigil_launcher::BUILD_ID, "<build>");
        replace_all(&s, vigil_launcher::VERSION, "<version>")
    };
    let mut t = String::new();
    {
        let p = g.lock();
        for (i, s) in p.steps.iter().enumerate() {
            t.push_str(&format!("step {i} {} | {}\n", name_of(s.state), mask(&s.detail)));
        }
        t.push_str(&format!("finished {}\n", u8::from(p.finished)));
        t.push_str(&format!("success {}\n", u8::from(p.success)));
        t.push_str(&format!("alreadyRunning {}\n", u8::from(p.already_running)));
        t.push_str(&format!("headline {}\n", mask(&p.headline)));
        t.push_str(&format!("message {}\n", mask(&p.message)));
    }
    // Every file under <work> except the logs and the pinned shortcuts (listed below), sorted.
    let mut paths = Vec::new();
    walk(work, &mut paths);
    let mut files = Vec::new();
    for p in paths {
        let rel = p.strip_prefix(work).unwrap_or(&p).to_string_lossy().replace('\\', "/");
        if rel.starts_with("data/logs/") || rel.starts_with("pinned/") {
            continue;
        }
        let mut sha = sha256::hex(&std::fs::read(&p).unwrap_or_default());
        if !embedded_sha.is_empty() && sha == embedded_sha {
            sha = "<embedded>".to_string();
        }
        files.push(format!("file {} {sha}", mask(&rel)));
    }
    files.sort();
    for f in &files {
        t.push_str(f);
        t.push('\n');
    }
    if let Ok(log) = std::fs::read(work.join("data").join("logs").join("launcher.log")) {
        let log = String::from_utf8_lossy(&log);
        for line in log.split_terminator('\n') {
            let line = line.strip_suffix('\r').unwrap_or(line);
            let rest = if line.len() > 21 { line.get(21..).unwrap_or(line) } else { line };
            t.push_str(&format!("log {}\n", mask(rest)));
        }
    }
    let pinned = work.join("pinned");
    if pinned.is_dir() {
        sys::co_initialize();
        let mut links = Vec::new();
        if let Ok(entries) = std::fs::read_dir(&pinned) {
            for e in entries.flatten() {
                let name = mask(&e.file_name().to_string_lossy());
                links.push(match read_link(&e.path()) {
                    Some((target, desc)) => format!("pinned {name} | {} | {}", mask(&target), mask(&desc)),
                    None => format!("pinned {name} | unreadable"),
                });
            }
        }
        sys::CoUninitialize();
        links.sort();
        for l in &links {
            t.push_str(l);
            t.push('\n');
        }
    }
    let _ = std::fs::write(out_path, t);
    0
}

// ── --score ──────────────────────────────────────────────────────────────────────────────────

fn score(corpus: &Path, out_path: &Path) -> i32 {
    let Ok(text) = std::fs::read(corpus) else { return 2 };
    let mut out = Vec::new();
    for line in text.split(|&b| b == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if line.is_empty() || line[0] == b'#' {
            continue;
        }
        let (class, title) = match line.iter().position(|&b| b == b'\t') {
            Some(tab) => (&line[..tab], &line[tab + 1..]),
            None => (line, &b""[..]),
        };
        // The corpus is C strings: a line ends at a NUL.
        let cut = |b: &[u8]| b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())].to_vec();
        out.extend_from_slice(vigil_handshake::score::for_launcher(&cut(class), &cut(title)).to_string().as_bytes());
        out.push(b'\t');
        out.extend_from_slice(line);
        out.push(b'\n');
    }
    let _ = std::fs::write(out_path, out);
    0
}

pub fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = |name: &str| args.windows(2).find(|w| w[0] == name).map(|w| w[1].clone());
    let has = |name: &str| args.iter().any(|a| a == name);
    let num = |name: &str, def: u32| opt(name).and_then(|v| v.parse().ok()).unwrap_or(def);
    let code = if has("--about") {
        println!("{} {}", vigil_launcher::VERSION, vigil_launcher::BUILD_ID);
        0
    } else if has("--render") {
        render(
            Path::new(&opt("--render").unwrap_or_default()),
            Path::new(&opt("--out").unwrap_or_default()),
            &opt("--scales").unwrap_or_else(|| "1".to_string()),
            num("--time", 0),
            opt("--fonts").as_deref().map(Path::new),
            opt("--fonts-exe").as_deref().map(Path::new),
            args.iter().find_map(|a| Place::of(a)).unwrap_or_default(),
        )
    } else if has("--menu-window") {
        match take_fonts(opt("--fonts").as_deref().map(Path::new), opt("--fonts-exe").as_deref().map(Path::new)) {
            Ok(()) => menu_window(num("--menu-window", 100), num("--hold", 0)),
            Err(code) => code,
        }
    } else if has("--flow") || has("--background") {
        let work = PathBuf::from(opt("--work").unwrap_or_default());
        let embedded = opt("--embedded").unwrap_or_else(|| "none".to_string());
        let (inject, online) = (num("--inject-timeout", 20_000), num("--online-timeout", 120_000));
        let out = PathBuf::from(opt("--out").unwrap_or_default());
        match (env_of(&work, &embedded, num("--pid", 0), inject, online), opt("--background")) {
            (None, _) => 2,
            (Some(env), None) if has("--answer") => {
                run_question(Env { only_pid: num("--ask", 0), ..env }, Path::new(&opt("--answer").unwrap_or_default()))
            }
            (Some(env), None) => run_flow(&work, env, num("--quit-after", 0), &out),
            (Some(env), Some(name)) => {
                let source = source_of(opt("--releases"), opt("--key"));
                let regular = source.map(|s| Regular::new(s, &env.version, &env.data_dir, Duration::from_millis(300)));
                run_background(
                    &name,
                    env,
                    regular,
                    opt("--answer").map(|answer| background::Asker {
                        program: std::env::current_exe().unwrap_or_default(),
                        arguments: [
                            "--flow",
                            "--work",
                            &work.to_string_lossy(),
                            "--embedded",
                            &embedded,
                            "--answer",
                            &answer,
                        ]
                        .map(String::from)
                        .to_vec(),
                        window: format!("{name}-Window"),
                    }),
                    Path::new(&opt("--pids").unwrap_or_default()),
                    num("--tick", 100),
                    &out,
                )
            }
        }
    } else if let Some(address) = opt("--update") {
        match source_of(Some(address), opt("--key")) {
            Some(source) => {
                let (version, program) = (opt("--version").unwrap_or_default(), opt("--program").unwrap_or_default());
                run_update(&source, &version, Path::new(&program))
            }
            None => 2,
        }
    } else if let Some(name) = opt("--stop") {
        i32::from(!background::stop(&name))
    } else if has("--score") {
        score(Path::new(&opt("--score").unwrap_or_default()), Path::new(&opt("--out").unwrap_or_default()))
    } else if args.len() == 4 && args[0] == "--make-link" {
        make_link(Path::new(&args[1]), Path::new(&args[2]), &args[3])
    } else {
        eprintln!(
            "usage: vigil-launcher-harness --about | --render | --flow | --background | --stop | --update | --score | --make-link ..."
        );
        2
    };
    std::process::exit(code);
}
