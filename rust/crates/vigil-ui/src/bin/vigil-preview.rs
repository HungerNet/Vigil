//! vigil-preview — the Rust preview harness (RUST_PLAN.md P7B, P7B_PLAN.md §3.3).
//!
//!   vigil-preview --gallery <scene> [--theme N] [--scale S] [--png out.png] [--raw out.rgba]
//!
//! Renders a gallery scene with the Rust toolkit into an offscreen framebuffer and writes the captured
//! frames (`--raw`: the RGBA bytes as glReadPixels returns them, bottom-up; `--png`: for review). A
//! scene with several captures writes `<name>.<frame>.<ext>` for each. Exit 0 written, 1 a scene or
//! output error, 77 no OpenGL framebuffer objects (CTest skips), 2 usage.

use std::process::ExitCode;
use vigil_ui::gallery::{self, Scene};
use vigil_ui::{gfx, png, sys, theme, widgets::Ui};

fn output_name(base: &str, frame: i32, many: bool) -> String {
    if !many {
        return base.to_string();
    }
    match base.rfind('.') {
        Some(dot) => format!("{}.{frame}{}", &base[..dot], &base[dot..]),
        None => format!("{base}.{frame}"),
    }
}

fn main() -> ExitCode {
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
    let Some(_window) = sys::GlWindow::create(pw, ph) else {
        eprintln!("no OpenGL context");
        return ExitCode::from(77);
    };
    sys::ext_load();
    // The frozen gallery digests are exact only on the renderer they were recorded on (P7C completion).
    println!(
        "renderer {} | {} | {}",
        sys::get_string(sys::VENDOR),
        sys::get_string(sys::RENDERER),
        sys::get_string(sys::VERSION)
    );
    vigil_ui::sound::set_sound_output_enabled(false);
    let (fbo, color_tex) = gfx::create_framebuffer(pw, ph);
    if fbo == 0 {
        eprintln!("no framebuffer objects");
        return ExitCode::from(77);
    }
    let texture = gfx::create_texture_rgba(8, 8, &gallery::test_texture_pixels());
    theme::set_theme(theme_index, 0, &theme::CustomTheme::default(), false);
    let mut ui = Ui::new();
    ui.fonts.initialize();
    let many = scene.captures.len() > 1;
    let png_out = opt("--png");
    let raw_out = opt("--raw");
    let mut failed = false;
    gallery::run(
        &scene,
        &mut ui,
        scale,
        texture,
        |_| {
            sys::glClearColor(0.0, 0.0, 0.0, 1.0);
            sys::glClear(sys::COLOR_BUFFER_BIT);
        },
        |frame, _| {
            sys::glFinish();
            let px = sys::read_pixels_rgba(pw, ph);
            if let Some(p) = &raw_out {
                let name = output_name(p, frame, many);
                failed |= std::fs::write(&name, &px).is_err();
            }
            if let Some(p) = &png_out {
                let name = output_name(p, frame, many);
                failed |= std::fs::write(&name, png::encode(pw as usize, ph as usize, &px)).is_err();
            }
        },
    );
    ui.r.release_resources();
    ui.fonts.release_graphics();
    gfx::delete_framebuffer_and_texture(fbo, color_tex);
    sys::delete_texture(texture);
    if failed {
        eprintln!("an output could not be written");
        return ExitCode::from(1);
    }
    println!("rendered {scene_path} ({pw}x{ph}, theme {theme_index}, scale {scale})");
    ExitCode::SUCCESS
}
