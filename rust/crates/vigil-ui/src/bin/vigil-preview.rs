//! vigil-preview — the Rust preview harness (RUST_PLAN.md P7B, P7B_PLAN.md §3.3).
//!
//!   vigil-preview --gallery <scene> [--theme N] [--scale S] [--png out.png] [--raw out.rgba] [--busy] [--soft|--both] [--core V]
//!
//! Renders a gallery scene with the Rust toolkit into an offscreen framebuffer and writes the captured
//! frames (`--raw`: the RGBA bytes as glReadPixels returns them, bottom-up; `--png`: for review). A
//! scene with several captures writes `<name>.<frame>.<ext>` for each. Exit 0 written, 1 a scene or
//! output error, 77 no OpenGL framebuffer objects (CTest skips), 2 usage.
//!
//! `--busy` draws every frame while OpenGL is as a game may leave it (`busy.rs`), and fails when a frame changes that.
//!
//! `--soft` draws in memory, without a graphics card. `--both` draws in memory and on the graphics card, writes the first (the same
//! on every computer), and fails when the second is not close to it; it is then written beside it, as `<name>.card.<ext>`.
//!
//! `--core V` draws with modern OpenGL of version V (32 for 3.2), in a context that has only that.

#[path = "vigil-preview/busy.rs"]
mod busy;

use std::cell::RefCell;
use std::process::ExitCode;
use vigil_ui::gallery::{self, Scene};
use vigil_ui::gfx::Renderer;
use vigil_ui::stage::{Place, Stage};
use vigil_ui::{png, sys, theme, widgets::Ui};

fn output_name(base: &str, frame: i32, many: bool) -> String {
    if !many {
        return base.to_string();
    }
    match base.rfind('.') {
        Some(dot) => format!("{}.{frame}{}", &base[..dot], &base[dot..]),
        None => format!("{base}.{frame}"),
    }
}

/// `out.png` → `out.card.png`.
fn card_name(name: &str) -> String {
    let dot = name.rfind('.').unwrap_or(name.len());
    format!("{}.card{}", &name[..dot], &name[dot..])
}

fn main() -> ExitCode {
    sys::limit_memory(1024);
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let Some(scene_path) = opt("--gallery") else {
        eprintln!("usage: vigil-preview --gallery <scene> [--theme N] [--scale S] [--png out.png] [--raw out.rgba]");
        return ExitCode::from(2);
    };
    let theme_index: i32 = opt("--theme").and_then(|t| t.parse().ok()).unwrap_or(0);
    let scale: f64 = opt("--scale").and_then(|s| s.parse().ok()).unwrap_or(1.0);
    if !(0.25..=4.0).contains(&scale) {
        eprintln!("--scale must be between 0.25 and 4");
        return ExitCode::from(2);
    }
    let text = match std::fs::read(&scene_path) {
        Ok(b) => String::from_utf8_lossy(&b).replace('\r', ""),
        Err(e) => {
            eprintln!("{scene_path}: {e}");
            return ExitCode::from(1);
        }
    };
    let scene = match Scene::parse(&text) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{scene_path}: {e}");
            return ExitCode::from(1);
        }
    };
    let pw = (f64::from(scene.w) * scale).round() as i32;
    let ph = (f64::from(scene.h) * scale).round() as i32;
    let place = args.iter().find_map(|a| Place::of(a)).unwrap_or_default();
    let core: Option<i32> = opt("--core").and_then(|v| v.parse().ok());
    let window = if place.card() { sys::GlWindow::with_version(pw, ph, core) } else { None };
    if place.card() {
        if window.is_none() {
            eprintln!("no OpenGL context");
            return ExitCode::from(77);
        }
        sys::ext_load();
        println!(
            "renderer {} | {} | {}",
            sys::get_string(sys::VENDOR),
            sys::get_string(sys::RENDERER),
            sys::get_string(sys::VERSION)
        );
    }
    vigil_ui::sound::set_sound_output_enabled(false);
    let Some(mut stage) = Stage::new(place, pw, ph) else {
        eprintln!("no framebuffer objects");
        return ExitCode::from(77);
    };
    let texture = stage.texture(8, 8, &gallery::test_texture_pixels());
    theme::set_theme(theme_index, 0, &theme::CustomTheme::default(), false);
    let mut ui = Ui::new();
    ui.r = Renderer::with_backend(Stage::backend(place, stage.soft()));
    ui.fonts.initialize();
    let many = scene.captures.len() > 1;
    let png_out = opt("--png");
    let raw_out = opt("--raw");
    let mut failed = false;
    let game = || -> Box<dyn busy::Game> {
        if core.is_some() { Box::new(busy::core::Busy::new()) } else { Box::new(busy::Busy::new()) }
    };
    let busy = RefCell::new(args.iter().any(|a| a == "--busy" && place.card()).then(game));
    let leave = || {
        if let Some(b) = busy.borrow_mut().as_mut() {
            b.leave();
        }
    };
    gallery::run(
        &scene,
        &mut ui,
        scale,
        texture,
        |_| {
            leave();
            stage.clear();
            if let Some(b) = busy.borrow_mut().as_mut() {
                b.enter();
            }
        },
        |frame, _| {
            leave();
            let picture = stage.picture();
            let verdict = picture.verdict();
            let mut files = vec![(false, &picture.rgba)];
            if let Some((close, how)) = &verdict {
                println!("frame {frame}: {how}");
                failed |= !close;
                files.extend(picture.card.as_ref().filter(|_| !close).map(|c| (true, c)));
            }
            for (card, px) in files {
                let name = |base: &String| {
                    let name = output_name(base, frame, many);
                    if card { card_name(&name) } else { name }
                };
                if let Some(p) = &raw_out {
                    failed |= std::fs::write(name(p), px).is_err();
                }
                if let Some(p) = &png_out {
                    failed |= std::fs::write(name(p), png::encode(pw as usize, ph as usize, px)).is_err();
                }
            }
        },
    );
    leave();
    if let Some(b) = busy.into_inner() {
        for d in b.differences().iter().take(20) {
            eprintln!("state: {d}");
        }
        failed |= !b.differences().is_empty();
    }
    ui.fonts.release_graphics(&mut ui.r);
    ui.r.release_resources();
    stage.close();
    if failed {
        eprintln!(
            "an output could not be written, OpenGL's state was changed, or the graphics card's picture is far off"
        );
        return ExitCode::from(1);
    }
    println!("memory {} MB at most", sys::peak_memory_mb());
    println!("rendered {scene_path} ({pw}x{ph}, theme {theme_index}, scale {scale})");
    ExitCode::SUCCESS
}
