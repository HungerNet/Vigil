//! ABI 5 (P7C_PLAN.md V10): the Rust interface behind its handle refuses null and hostile arguments
//! without panicking or poisoning itself, and a panic inside a call is caught and poisons the handle
//! (every later call answers "poisoned"). No OpenGL context exists here: nothing below draws.
//! ABI 6 (P7C_COMPLETION_PLAN.md §3.2, V5): the world highlight's colors equal the ones the runtime
//! packed from the C++ theme (tests/fixtures/ui/highlight.txt), and commands 16 and 17.

#![allow(unsafe_code)] // calling the exported `unsafe extern "C"` functions, as the runtime does

use std::ptr::{null, null_mut};

use vigil_rs::abi::*;
use vigil_rs::{STATUS_OK, STATUS_PANICKED, STATUS_POISONED, STATUS_REFUSED};

/// The interface records a caught panic's text process-wide (one client thread in Vigil.dll): the
/// tests take turns.
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn serial() -> std::sync::MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn s(b: &[u8]) -> VigilRsStr {
    VigilRsStr::of(b)
}

fn bare_host() -> VigilRsUiHost {
    VigilRsUiHost { context: null_mut(), query: None, action: None, fonts: [s(b""), s(b""), s(b""), s(b"")] }
}

fn new_ui() -> *mut VigilRsUi {
    let h = bare_host();
    let mut u = null_mut();
    // SAFETY: a readable host, a writable out pointer.
    assert_eq!(unsafe { vigil_rs_ui_new(&h, &mut u) }, STATUS_OK);
    assert!(!u.is_null());
    u
}

fn command(u: *mut VigilRsUi, kind: u32, a: VigilRsStr) -> i32 {
    // SAFETY: a live (or null) handle; the ranges are the caller's.
    unsafe { vigil_rs_ui_command(u, kind, a, s(b""), s(b""), s(b"")) }
}

fn message(u: *const VigilRsUi) -> String {
    let mut buf = [0u8; 512];
    // SAFETY: a live (or null) handle, a writable buffer of that size.
    let n = unsafe { vigil_rs_ui_message(u, buf.as_mut_ptr(), buf.len()) };
    String::from_utf8_lossy(&buf[..n.min(buf.len())]).into_owned()
}

fn trace(u: *mut VigilRsUi, kind: u32) -> (i32, String) {
    let mut out = VigilRsBuffer { ptr: null_mut(), len: 0 };
    // SAFETY: a live handle, no engine, a writable out buffer.
    let st = unsafe { vigil_rs_ui_trace(u, null_mut(), kind, s(b""), &mut out) };
    let text = if out.ptr.is_null() {
        String::new()
    } else {
        // SAFETY: a buffer handed out by vigil_rs_ui_trace, read before it is freed.
        String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(out.ptr, out.len) }).into_owned()
    };
    // SAFETY: released exactly once (a null buffer is ignored).
    unsafe { vigil_rs_buffer_free(out) };
    (st, text)
}

#[test]
fn null_handles_and_outputs_are_refused() {
    let _turn = serial();
    let h = bare_host();
    let mut u: *mut VigilRsUi = std::ptr::NonNull::dangling().as_ptr(); // overwritten with null
    // SAFETY: each call's null arguments are refused before anything is read.
    unsafe {
        assert_eq!(vigil_rs_ui_new(null(), &mut u), STATUS_REFUSED);
        assert!(u.is_null(), "a refused creation writes a null handle");
        assert_eq!(vigil_rs_ui_new(&h, null_mut()), STATUS_REFUSED);
        let n: *mut VigilRsUi = null_mut();
        assert_eq!(vigil_rs_ui_render(n, null_mut(), 0, 800, 600, 0.0, 1), STATUS_REFUSED);
        assert_eq!(vigil_rs_ui_input(n, 1, 0, 0, 0, 0, 0.0), STATUS_REFUSED);
        assert_eq!(command(n, 1, s(b"")), STATUS_REFUSED);
        let mut st = VigilRsUiState::default();
        assert_eq!(vigil_rs_ui_state(n, &mut st), STATUS_REFUSED);
        assert_eq!(vigil_rs_ui_selftest_panic(n, 1), STATUS_REFUSED);
        assert_eq!(vigil_rs_ui_message(null(), null_mut(), 0), 0);
        vigil_rs_ui_free(null_mut());

        let ui = new_ui();
        assert_eq!(vigil_rs_ui_state(ui, null_mut()), STATUS_REFUSED);
        assert_eq!(vigil_rs_ui_trace(ui, null_mut(), 3, s(b""), null_mut()), STATUS_REFUSED);
        assert_eq!(vigil_rs_ui_selftest_panic(ui, 9), STATUS_REFUSED, "an unknown fault place");
        assert_eq!(vigil_rs_ui_state(ui, &mut st), STATUS_OK, "nothing above poisoned the handle");
        vigil_rs_ui_free(ui);
    }
}

#[test]
fn hostile_arguments_are_refused_without_poisoning() {
    let _turn = serial();
    let ui = new_ui();
    assert_eq!(command(ui, 99, s(b"")), STATUS_REFUSED);
    assert!(message(ui).contains("unknown command"), "{}", message(ui));
    // A null range with a length, and a range far beyond any document.
    assert_eq!(command(ui, 6, VigilRsStr { ptr: null(), len: 5 }), STATUS_REFUSED);
    let big = [b'x'; 16];
    assert_eq!(command(ui, 7, VigilRsStr { ptr: big.as_ptr(), len: usize::MAX / 2 }), STATUS_REFUSED);
    assert_eq!(command(ui, 15, s(b"not a number")), STATUS_REFUSED);
    // Invalid UTF-8 is taken as the C++ App takes its std::string (lossily), never refused or fatal.
    assert_eq!(command(ui, 8, s(&[0xFF, 0xFE])), STATUS_OK, "invalid UTF-8");
    // SAFETY: a live handle.
    assert_eq!(unsafe { vigil_rs_ui_input(ui, 99, 0, 0, 0, 0, 0.0) }, STATUS_REFUSED);
    // Extreme but well-formed input is accepted.
    // SAFETY: a live handle.
    unsafe {
        assert_eq!(vigil_rs_ui_input(ui, 1, i32::MIN, i32::MAX, 0, 0, 0.0), STATUS_OK);
        assert_eq!(vigil_rs_ui_input(ui, 3, 0, 0, 0, 0, f64::NAN), STATUS_OK);
        assert_eq!(vigil_rs_ui_input(ui, 4, -1, 0, 0, 0, 0.0), STATUS_OK);
        assert_eq!(vigil_rs_ui_input(ui, 5, 0x7FFF_FFFF, 1, 1, 1, 0.0), STATUS_OK);
    }
    // Still healthy: it opens, and says so.
    assert_eq!(command(ui, 1, s(b"")), STATUS_OK);
    let mut st = VigilRsUiState::default();
    // SAFETY: a live handle, a writable state.
    assert_eq!(unsafe { vigil_rs_ui_state(ui, &mut st) }, STATUS_OK);
    assert_eq!(st.open, 1);
    let (code, text) = trace(ui, 3);
    assert_eq!(code, STATUS_OK);
    assert!(text.starts_with("open 1 "), "{text}");
    // SAFETY: freed once.
    unsafe { vigil_rs_ui_free(ui) };
}

fn highlight(c: f32) -> (i32, u32, u32) {
    let (mut sev, mut ver) = (0u32, 0u32);
    // SAFETY: two writable u32s.
    let st = unsafe { vigil_rs_theme_highlight(c, &mut sev, &mut ver) };
    (st, sev, ver)
}

/// Every row of tests/fixtures/ui/highlight.txt (VigilUiFixtures, from the C++ theme; frozen since the P8 completion): the theme set as
/// the interface sets it, the colors read through the ABI.
#[test]
fn highlight_colors_match_the_cpp_theme() {
    use vigil_ui::theme::{CustomTheme, set_theme, themes, tick_theme};
    let _turn = serial();
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tests/fixtures/ui/highlight.txt");
    let text = std::fs::read_to_string(path).expect("tests/fixtures/ui/highlight.txt");
    let mut rows = 0usize;
    let mut current = String::new();
    for line in text.lines().filter(|l| l.starts_with("highlight ")) {
        let f: Vec<&str> = line.split(' ').collect();
        assert_eq!(f.len(), 5, "{line}");
        let label = f[1];
        if label != current {
            current = label.to_string();
            let p: Vec<&str> = label.split(':').collect();
            if p[0] == "builtin" {
                set_theme(p[1].parse().unwrap(), 0, &CustomTheme::default(), false);
            } else {
                let c = CustomTheme {
                    base: p[1].parse().unwrap(),
                    hue: f32::from_bits(u32::from_str_radix(p[2], 16).unwrap()),
                    tint: f32::from_bits(u32::from_str_radix(p[3], 16).unwrap()),
                    ..CustomTheme::default()
                };
                set_theme(themes().len() as i32, 0, &c, false);
            }
            tick_theme(1000.0 + rows as f64, 0.0); // motion off: the change is immediate
        }
        let c = f32::from_bits(u32::from_str_radix(f[2], 16).unwrap());
        let (st, sev, ver) = highlight(c);
        assert_eq!(st, STATUS_OK);
        assert_eq!(format!("{sev:06x}"), f[3], "{line}: severity");
        assert_eq!(format!("{ver:06x}"), f[4], "{line}: verdict");
        rows += 1;
    }
    assert!(rows > 2000, "{rows} rows");
}

/// The fixture covers the themes; the accent choice and higher contrast change the accent, the first
/// chart color, the secondary text and the borders only (as `setTheme` and `withHigherContrast` did in
/// C++), never the severity or the verdict color: the highlight is the same under every combination.
#[test]
fn highlight_colors_do_not_depend_on_accent_or_contrast() {
    use vigil_ui::theme::{CustomTheme, accent_choices, set_theme, themes, tick_theme};
    let _turn = serial();
    let mut now = 5000.0;
    for index in 0..themes().len() as i32 {
        set_theme(index, 0, &CustomTheme::default(), false);
        now += 1.0;
        tick_theme(now, 0.0);
        let base: Vec<_> = (0..=40).map(|i| highlight(i as f32 * 2.5)).collect();
        for accent in 0..accent_choices().len() as i32 {
            for contrast in [false, true] {
                set_theme(index, accent, &CustomTheme::default(), contrast);
                now += 1.0;
                tick_theme(now, 0.0);
                let got: Vec<_> = (0..=40).map(|i| highlight(i as f32 * 2.5)).collect();
                assert_eq!(got, base, "theme {index} accent {accent} contrast {contrast}");
            }
        }
    }
}

#[test]
fn highlight_refuses_null_outputs_and_non_finite_confidence() {
    let _turn = serial();
    let mut v = 0u32;
    // SAFETY: the null outputs are refused before anything is written.
    unsafe {
        assert_eq!(vigil_rs_theme_highlight(50.0, null_mut(), &mut v), STATUS_REFUSED);
        assert_eq!(vigil_rs_theme_highlight(50.0, &mut v, null_mut()), STATUS_REFUSED);
    }
    assert_eq!(highlight(f32::NAN).0, STATUS_REFUSED);
    assert_eq!(highlight(f32::INFINITY).0, STATUS_REFUSED);
    assert_eq!(highlight(-1e30).0, STATUS_OK, "finite values clamp");
}

#[test]
fn commands_16_to_18_are_accepted() {
    let _turn = serial();
    let ui = new_ui();
    assert_eq!(command(ui, 16, s(b"1")), STATUS_OK);
    assert_eq!(command(ui, 16, s(b"0")), STATUS_OK);
    assert_eq!(command(ui, 17, s(b"")), STATUS_OK);
    assert_eq!(command(ui, 18, s(&vigil_app::marked::encode(&[]))), STATUS_OK);
    assert_eq!(command(ui, 18, s(b"x")), STATUS_REFUSED, "a record of marked players that is none");
    assert_eq!(command(ui, 19, s(b"")), STATUS_REFUSED, "19 is not a command");
    // SAFETY: freed once.
    unsafe { vigil_rs_ui_free(ui) };
}

#[test]
fn a_panic_in_a_call_poisons_the_interface() {
    let _turn = serial();
    for place in [2u32, 3] {
        let ui = new_ui();
        // SAFETY: a live handle.
        assert_eq!(unsafe { vigil_rs_ui_selftest_panic(ui, place) }, STATUS_OK);
        // An input does not consume a command's fault, nor a command an input's.
        let other = if place == 2 {
            command(ui, 4, s(b""))
        } else {
            // SAFETY: a live handle.
            unsafe { vigil_rs_ui_input(ui, 1, 0, 0, 0, 0, 0.0) }
        };
        assert_eq!(other, STATUS_OK, "place {place}: another kind of call is not the fault's");
        let hit = if place == 2 {
            // SAFETY: a live handle.
            unsafe { vigil_rs_ui_input(ui, 1, 0, 0, 0, 0, 0.0) }
        } else {
            command(ui, 4, s(b""))
        };
        assert_eq!(hit, STATUS_PANICKED, "place {place}");
        assert!(message(ui).contains("self-test panic"), "{}", message(ui));
        assert_eq!(command(ui, 1, s(b"")), STATUS_POISONED);
        let mut st = VigilRsUiState::default();
        // SAFETY: a live (poisoned) handle, a writable state.
        assert_eq!(unsafe { vigil_rs_ui_state(ui, &mut st) }, STATUS_POISONED);
        // SAFETY: a poisoned handle is still freed once.
        unsafe { vigil_rs_ui_free(ui) };
    }
}
