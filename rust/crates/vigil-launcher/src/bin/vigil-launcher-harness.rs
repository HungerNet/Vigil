//! vigil-launcher-harness — the Rust launcher's harness (P8_PLAN.md §2.1), twin of the C++
//! `VigilLauncherHarness` (tools/launcher/launcher_harness.cpp, removed with the C++ launcher at the P8
//! completion; last built in 1.0-dev.31): the same command line, the same outputs, byte for byte.
//! tools/ci/launcher_parity.py compares its outputs with the frozen references
//! (tests/fixtures/launcher-reference), and with a 1.0-dev.31 build's C++ harness given `--cpp-dir`.
//!
//!   --about                                  "<version> <build>"
//!   --render <scenes.json> --out <dir> (--fonts <dir> | --fonts-exe <Vigil.exe>) [--scales 1,1.5] [--time N] [--soft|--both]
//!        every scene at every scale, offscreen: <out>/<scene>@<scale>.rgba (bottom-up rows),
//!        <out>/probes.txt (size, buttons, the message's wrapped lines); --time N draws each frame N more
//!        times and writes <out>/timing.txt (microseconds per frame). Exit 77 without framebuffer objects.
//!        --soft: in memory, without a graphics card; --both: in memory and on the graphics card, which must come close
//!        (<out>/<scene>@<scale>.card.rgba where it does not; exit 1).
//!        --fonts-exe takes the four faces from an executable's resources (RCDATA 201–204) with the
//!        product's reader — the instruments pass Vigil.exe, so the frames use the fonts it ships;
//!        --fonts names a folder of the four Inter files instead (assets/fonts).
//!   --flow --work <dir> --embedded <file|none> --pid <n> [--inject-timeout ms] [--online-timeout ms]
//!          [--quit-after ms] --out <transcript>
//!        the launcher's real worker in <work>, looking only at <pid>'s windows (see the C++ twin)
//!   --score <corpus> --out <file>            each "<class>\t<title>" line scored as the game window
//!   --make-link <lnk> <target> <description> a shell shortcut (the pinned-taskbar scenarios)

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use vigil_formats::json::{self, Value};
use vigil_launcher::flow::{self, Env, Progress, Shared, StepState};
use vigil_launcher::{sha256, sys, view};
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

extern "system" fn hidden_proc(h: sys::Handle, m: u32, w: usize, l: isize) -> isize {
    sys::DefWindowProcW(h, m, w, l)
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
    if let Some(exe) = fonts_exe {
        // The fonts the product carries: Vigil.exe's RCDATA 201–204, through the product's own reader.
        let module = sys::load_resources_of(exe);
        let faces = vigil_launcher::fonts_of(module);
        if module == 0 || faces.iter().any(|f| f.is_empty()) {
            eprintln!("{}: no fonts in its resources", exe.display());
            return 1;
        }
        vigil_ui::font::set_font_data(faces);
    } else if let Some(dir) = fonts_dir {
        if !load_fonts(dir) {
            return 1;
        }
    } else {
        eprintln!("--render needs --fonts <dir> (assets/fonts) or --fonts-exe <Vigil.exe>");
        return 2;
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
    let mut probes = String::new();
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
            let frame = |renderer: &mut Renderer, fonts: &mut Fonts| {
                stage.clear();
                renderer.begin(pw, ph, scale, false);
                fonts.set_scale(scale);
                let b = view::draw_frame(renderer, fonts, &snap, now, opened_at, mx, my, &version);
                renderer.end();
                b
            };
            let buttons = frame(&mut renderer, &mut fonts);
            let picture = stage.picture();
            let name = format!("{}@{}", text(sc.get("name")), scale_text);
            let _ = std::fs::write(out_dir.join(format!("{name}.rgba")), &picture.rgba);
            if let (Some((false, how)), Some(card)) = (picture.verdict(), &picture.card) {
                eprintln!("{name}: {how}");
                let _ = std::fs::write(out_dir.join(format!("{name}.card.rgba")), card);
                far += 1;
            }
            probes.push_str(&format!("scene {name} {pw}x{ph}\n"));
            for b in &buttons {
                probes
                    .push_str(&format!("  button {} {:.3} {:.3} {:.3} {:.3}\n", b.id, b.rc.x, b.rc.y, b.rc.w, b.rc.h));
            }
            if snap.finished {
                for line in fonts.wrap(&type_::SMALL, &snap.message, view::message_width(snap.success)) {
                    probes.push_str(&format!("  wrap {line}\n"));
                }
            }
            if time_n > 0 {
                let a = Instant::now();
                for _ in 0..time_n {
                    frame(&mut renderer, &mut fonts);
                }
                if place.card() {
                    vigil_ui::sys::glFinish();
                }
                let us = a.elapsed().as_secs_f64() * 1e6 / f64::from(time_n);
                timing.push_str(&format!("{name} {us:.2}\n"));
            }
        }
    }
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

#[allow(clippy::too_many_arguments)]
fn run_flow(
    work: &Path,
    embedded_arg: &str,
    pid: u32,
    inject: u32,
    online: u32,
    quit_after: u32,
    out_path: &Path,
) -> i32 {
    let embedded: Vec<u8> = if embedded_arg == "none" {
        Vec::new()
    } else {
        match std::fs::read(embedded_arg) {
            Ok(b) => b,
            Err(_) => {
                eprintln!("cannot read {embedded_arg}");
                return 2;
            }
        }
    };
    let embedded: &'static [u8] = Box::leak(embedded.into_boxed_slice());
    let env = Env {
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
    };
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
        // C strings: the C++ twin stops at a NUL.
        let cut = |b: &[u8]| b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())].to_vec();
        out.extend_from_slice(vigil_handshake::score::for_launcher(&cut(class), &cut(title)).to_string().as_bytes());
        out.push(b'\t');
        out.extend_from_slice(line);
        out.push(b'\n');
    }
    let _ = std::fs::write(out_path, out);
    0
}

fn main() {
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
    } else if has("--flow") {
        run_flow(
            Path::new(&opt("--work").unwrap_or_default()),
            &opt("--embedded").unwrap_or_else(|| "none".to_string()),
            num("--pid", 0),
            num("--inject-timeout", 20_000),
            num("--online-timeout", 120_000),
            num("--quit-after", 0),
            Path::new(&opt("--out").unwrap_or_default()),
        )
    } else if has("--score") {
        score(Path::new(&opt("--score").unwrap_or_default()), Path::new(&opt("--out").unwrap_or_default()))
    } else if args.len() == 4 && args[0] == "--make-link" {
        make_link(Path::new(&args[1]), Path::new(&args[2]), &args[3])
    } else {
        eprintln!("usage: vigil-launcher-harness --about | --render ... | --flow ... | --score ... | --make-link ...");
        2
    };
    std::process::exit(code);
}
