//! The operation codes of the tape's channels other than `jni` and `vm` (P9_PLAN.md §4.2): one code per
//! boundary call of the runtime. Records of the `abi` and `callback` channels are made in the
//! runtime's `parts`; the platform's are made in `vigil-dll` (`join.rs`).

use crate::tape::tag;

/// `abi`: the calls into the engine, the services and the interface, one code each. The names are those of the C interface
/// (`vigil_rs_*`, version 8) these calls went through when the frozen tapes were recorded.
/// The memory and answer helpers (`buffer_free`, `out_put`, `identity_config_put`, `fetch_put`) are not
/// recorded: they carry nothing the runtime decides.
pub mod abi {
    pub const ABI_VERSION: u16 = 1;
    pub const LAYOUT_DIGEST: u16 = 2;
    pub const BUILD_INFO: u16 = 3;
    pub const PANIC_UNWINDS: u16 = 4;
    pub const ENGINE_NEW: u16 = 5;
    pub const ENGINE_FREE: u16 = 6;
    pub const ENGINE_CHECK_SCHEMA: u16 = 7;
    pub const ENGINE_SET_CONFIG: u16 = 8;
    pub const ENGINE_RESET_SESSION: u16 = 9;
    pub const ENGINE_WORLD_CHANGED: u16 = 10;
    pub const ENGINE_FRAME: u16 = 11;
    pub const ENGINE_DIGEST: u16 = 12;
    pub const ENGINE_DUMP: u16 = 13;
    pub const ENGINE_SET_PATHS: u16 = 14;
    pub const ENGINE_FLUSH_HISTORY: u16 = 15;
    pub const ENGINE_TAKE_LOG: u16 = 16;
    pub const ENGINE_MESSAGE: u16 = 17;
    pub const ENGINE_SELFTEST_PANIC: u16 = 18;
    pub const SERVICES_NEW: u16 = 19;
    pub const SERVICES_FREE: u16 = 20;
    pub const SERVICES_RUN: u16 = 21;
    pub const SERVICES_MESSAGE: u16 = 22;
    pub const SERVICES_SELFTEST_PANIC: u16 = 23;
    pub const IDENTITY_NEW: u16 = 24;
    pub const IDENTITY_FREE: u16 = 25;
    pub const IDENTITY_OBSERVE: u16 = 26;
    pub const IDENTITY_REQUEST: u16 = 27;
    pub const IDENTITY_CHAT: u16 = 28;
    pub const IDENTITY_RESET: u16 = 29;
    pub const IDENTITY_STOP: u16 = 30;
    pub const IDENTITY_TAKE: u16 = 31;
    pub const IDENTITY_VIEW: u16 = 32;
    pub const IDENTITY_DIGEST: u16 = 33;
    pub const IDENTITY_STATUS: u16 = 34;
    pub const IDENTITY_MESSAGE: u16 = 35;
    pub const IDENTITY_SELFTEST_PANIC: u16 = 36;
    pub const UI_NEW: u16 = 37;
    pub const UI_FREE: u16 = 38;
    pub const UI_RENDER: u16 = 39;
    pub const UI_INPUT: u16 = 40;
    pub const UI_COMMAND: u16 = 41;
    pub const UI_STATE: u16 = 42;
    pub const UI_TRACE: u16 = 43;
    pub const UI_MESSAGE: u16 = 44;
    pub const UI_SELFTEST_PANIC: u16 = 45;
    pub const THEME_HIGHLIGHT: u16 = 46;
    pub const ENGINE_QUERY: u16 = 47;
    pub const SCHEMA_DOCUMENT: u16 = 48;
    pub const SCHEMA_WARNS: u16 = 49;
    pub const ENGINE_EDIT_MARKS: u16 = 50;
    pub const ENGINE_PARITY: u16 = 51;
    pub const ENGINE_BODIES: u16 = 52;
}

/// `callback`: a component calling the runtime's host (inward).
pub mod callback {
    /// The interface's host query (`VigilRsUiHost::query`): kind, argument → the `wire` answer.
    pub const UI_QUERY: u16 = 1;
    /// The interface's host action: kind, argument, number → result.
    pub const UI_ACTION: u16 = 2;
    /// The identity service's settings (the Bordic key masked).
    pub const IDENTITY_CONFIG: u16 = 3;
    pub const IDENTITY_CLOCK: u16 = 4;
    pub const IDENTITY_LOG: u16 = 5;
    /// A request (the URL's `key=` value masked) → ok, status, body, error.
    pub const IDENTITY_FETCH: u16 = 6;
    pub const IDENTITY_TAP: u16 = 7;
}

/// `entry`: the game or Windows entering the runtime (inward). BEGIN carries the inputs, END the outputs.
pub mod entry {
    /// The bootstrap thread, from DLL load (thread 0). It never returns while the game runs (G4).
    pub const BOOTSTRAP: u16 = 1;
    /// `VigilClientPump.nativeClientPump` (the scheduled pump).
    pub const CLIENT_PUMP: u16 = 2;
    /// `VigilRenderGlobal.nativeAfterRenderEntities` (the world pass).
    pub const AFTER_RENDER_ENTITIES: u16 = 3;
    /// `VigilHitboxInstaller.nativeInstallRenderGlobal`.
    pub const INSTALL_RENDER_GLOBAL: u16 = 4;
    /// The window procedure: message, wParam, lParam → handled, result.
    pub const WINDOW_MESSAGE: u16 = 5;
    /// The `SwapBuffers` hook (the frame pump and the interface frame).
    pub const SWAP_BUFFERS: u16 = 6;
}

/// `clock`: the runtime's clock reads (inputs; END carries the value).
pub mod clock {
    /// `GetTickCount64` → u64.
    pub const TICK_COUNT: u16 = 1;
    /// `QueryPerformanceCounter` → i64.
    pub const PERF_COUNTER: u16 = 2;
    /// `QueryPerformanceFrequency` → i64.
    pub const PERF_FREQUENCY: u16 = 3;
    /// `time(nullptr)` → i64.
    pub const TIME: u16 = 4;
    /// `localtime_s(t)`: t → year, month, day, hour, minute, second, weekday, day of year, DST.
    pub const LOCAL_TIME: u16 = 5;
    /// The wall clock in milliseconds since the epoch → f64.
    pub const EPOCH_MS: u16 = 6;
    /// `steady_clock::now()` (the drivers' cost measurements) → i64 ticks.
    pub const STEADY: u16 = 7;
}

/// `win`: the runtime's Win32 window calls. BEGIN: what it passes (compared);
/// END: what it gets back (replayed).
pub mod win {
    /// `WindowFromDC` → the window (u64).
    pub const WINDOW_FROM_DC: u16 = 1;
    /// `GetClientRect(window)` → ok, left, top, right, bottom.
    pub const CLIENT_RECT: u16 = 2;
    /// `MapVirtualKeyA(code, type)` → u32.
    pub const MAP_VIRTUAL_KEY: u16 = 3;
    /// `GetKeyState(vk)` → i16 (as i32).
    pub const KEY_STATE: u16 = 4;
    /// A key's name in the keyboard layout (`core/key_names` `keyName`) → bytes.
    pub const KEY_NAME: u16 = 5;
    /// `SetCursor(LoadCursorA(nullptr, id))`: the system cursor id.
    pub const SET_CURSOR: u16 = 6;
    /// `ShellExecuteA(open, path)` → its result.
    pub const SHELL_OPEN: u16 = 7;
}

/// `file`: a file the runtime wrote: path, size and FNV-1a 64 digest (outputs).
pub mod file {
    /// The file now holds exactly these bytes (`config.json`, a trace's header).
    pub const REPLACE: u16 = 1;
    /// These bytes were appended (a trace's frame).
    pub const APPEND: u16 = 2;
}

/// `platform`: the runtime and its platform layer (`vigil-platform`).
pub mod platform {
    /// The bootstrap reads whether a scheduled pump is still in flight (set by the client thread) → bool.
    pub const PUMP_INFLIGHT: u16 = 1;
    /// The launcher signal (`Ready`; UTF-16 bytes) → whether the launcher waited.
    pub const SIGNAL_LAUNCHER: u16 = 2;
    /// Hook health for Status: the present hook's patched slots → i32.
    pub const PRESENT_HOOK_SLOTS: u16 = 3;
    /// Hook health for Status: whether the window procedure hook receives messages → bool.
    pub const WINDOW_HOOK_ACTIVE: u16 = 4;
    /// The bootstrap claims the process for this runtime (`vigil-handshake`) → whether it may run. A refusal's
    /// report is nested in the call.
    pub const CLAIM_RUNTIME: u16 = 5;
    /// The bootstrap's game window search (its log lines nested in the call) → the window (U64, 0: none).
    pub const FIND_GAME_WINDOW: u16 = 6;
    /// The bootstrap installs the window procedure and present hooks (their log lines nested) → nothing.
    pub const INSTALL_HOOKS: u16 = 7;
    /// The bootstrap loop's hook upkeep, every 50 ms (re-hook log lines nested) → nothing.
    pub const ENSURE_HOOKS: u16 = 8;
    /// The identity tools' HTTPS transport: the URL (`key=` masked) → ok, status, body, error.
    pub const HTTP_GET: u16 = 9;
    /// The bootstrap asks Java to say when the game ends (its calls into Java and its log lines nested) → nothing. On
    /// tapes whose header has "savesAtClose" (since 1.0-dev.38).
    pub const ADD_SHUTDOWN_HOOK: u16 = 10;
}

/// `log`: a line given to the runtime's one log writer (`vigil-runtime` `log.rs`, P9_PLAN.md D10): the
/// channel and the message, as bytes. The C++ runtime's lines reach it through `core/log`'s forwarding.
pub mod log {
    pub const WRITE: u16 = 1;
}

/// `(tag, op, name)` for every operation.
pub const OPS: &[(u8, u16, &str)] = &[
    (tag::ABI, abi::ABI_VERSION, "vigil_rs_abi_version"),
    (tag::ABI, abi::LAYOUT_DIGEST, "vigil_rs_layout_digest"),
    (tag::ABI, abi::BUILD_INFO, "vigil_rs_build_info"),
    (tag::ABI, abi::PANIC_UNWINDS, "vigil_rs_panic_unwinds"),
    (tag::ABI, abi::ENGINE_NEW, "vigil_rs_engine_new"),
    (tag::ABI, abi::ENGINE_FREE, "vigil_rs_engine_free"),
    (tag::ABI, abi::ENGINE_CHECK_SCHEMA, "vigil_rs_engine_check_schema"),
    (tag::ABI, abi::ENGINE_SET_CONFIG, "vigil_rs_engine_set_config"),
    (tag::ABI, abi::ENGINE_RESET_SESSION, "vigil_rs_engine_reset_session"),
    (tag::ABI, abi::ENGINE_WORLD_CHANGED, "vigil_rs_engine_world_changed"),
    (tag::ABI, abi::ENGINE_FRAME, "vigil_rs_engine_frame"),
    (tag::ABI, abi::ENGINE_DIGEST, "vigil_rs_engine_digest"),
    (tag::ABI, abi::ENGINE_DUMP, "vigil_rs_engine_dump"),
    (tag::ABI, abi::ENGINE_SET_PATHS, "vigil_rs_engine_set_paths"),
    (tag::ABI, abi::ENGINE_FLUSH_HISTORY, "vigil_rs_engine_flush_history"),
    (tag::ABI, abi::ENGINE_TAKE_LOG, "vigil_rs_engine_take_log"),
    (tag::ABI, abi::ENGINE_MESSAGE, "vigil_rs_engine_message"),
    (tag::ABI, abi::ENGINE_SELFTEST_PANIC, "vigil_rs_engine_selftest_panic"),
    (tag::ABI, abi::SERVICES_NEW, "vigil_rs_services_new"),
    (tag::ABI, abi::SERVICES_FREE, "vigil_rs_services_free"),
    (tag::ABI, abi::SERVICES_RUN, "vigil_rs_services_run"),
    (tag::ABI, abi::SERVICES_MESSAGE, "vigil_rs_services_message"),
    (tag::ABI, abi::SERVICES_SELFTEST_PANIC, "vigil_rs_services_selftest_panic"),
    (tag::ABI, abi::IDENTITY_NEW, "vigil_rs_identity_new"),
    (tag::ABI, abi::IDENTITY_FREE, "vigil_rs_identity_free"),
    (tag::ABI, abi::IDENTITY_OBSERVE, "vigil_rs_identity_observe"),
    (tag::ABI, abi::IDENTITY_REQUEST, "vigil_rs_identity_request"),
    (tag::ABI, abi::IDENTITY_CHAT, "vigil_rs_identity_chat"),
    (tag::ABI, abi::IDENTITY_RESET, "vigil_rs_identity_reset"),
    (tag::ABI, abi::IDENTITY_STOP, "vigil_rs_identity_stop"),
    (tag::ABI, abi::IDENTITY_TAKE, "vigil_rs_identity_take"),
    (tag::ABI, abi::IDENTITY_VIEW, "vigil_rs_identity_view"),
    (tag::ABI, abi::IDENTITY_DIGEST, "vigil_rs_identity_digest"),
    (tag::ABI, abi::IDENTITY_STATUS, "vigil_rs_identity_status"),
    (tag::ABI, abi::IDENTITY_MESSAGE, "vigil_rs_identity_message"),
    (tag::ABI, abi::IDENTITY_SELFTEST_PANIC, "vigil_rs_identity_selftest_panic"),
    (tag::ABI, abi::UI_NEW, "vigil_rs_ui_new"),
    (tag::ABI, abi::UI_FREE, "vigil_rs_ui_free"),
    (tag::ABI, abi::UI_RENDER, "vigil_rs_ui_render"),
    (tag::ABI, abi::UI_INPUT, "vigil_rs_ui_input"),
    (tag::ABI, abi::UI_COMMAND, "vigil_rs_ui_command"),
    (tag::ABI, abi::UI_STATE, "vigil_rs_ui_state"),
    (tag::ABI, abi::UI_TRACE, "vigil_rs_ui_trace"),
    (tag::ABI, abi::UI_MESSAGE, "vigil_rs_ui_message"),
    (tag::ABI, abi::UI_SELFTEST_PANIC, "vigil_rs_ui_selftest_panic"),
    (tag::ABI, abi::THEME_HIGHLIGHT, "vigil_rs_theme_highlight"),
    (tag::ABI, abi::ENGINE_QUERY, "vigil_rs_engine_query"),
    (tag::ABI, abi::SCHEMA_DOCUMENT, "vigil_rs_schema_document"),
    (tag::ABI, abi::SCHEMA_WARNS, "vigil_rs_schema_warns"),
    (tag::ABI, abi::ENGINE_EDIT_MARKS, "vigil_rs_engine_edit_marks"),
    (tag::ABI, abi::ENGINE_PARITY, "vigil_rs_engine_parity"),
    (tag::ABI, abi::ENGINE_BODIES, "vigil_rs_engine_bodies"),
    (tag::CALLBACK, callback::UI_QUERY, "ui.query"),
    (tag::CALLBACK, callback::UI_ACTION, "ui.action"),
    (tag::CALLBACK, callback::IDENTITY_CONFIG, "identity.config"),
    (tag::CALLBACK, callback::IDENTITY_CLOCK, "identity.clock"),
    (tag::CALLBACK, callback::IDENTITY_LOG, "identity.log"),
    (tag::CALLBACK, callback::IDENTITY_FETCH, "identity.fetch"),
    (tag::CALLBACK, callback::IDENTITY_TAP, "identity.tap"),
    (tag::ENTRY, entry::BOOTSTRAP, "bootstrap"),
    (tag::ENTRY, entry::CLIENT_PUMP, "nativeClientPump"),
    (tag::ENTRY, entry::AFTER_RENDER_ENTITIES, "nativeAfterRenderEntities"),
    (tag::ENTRY, entry::INSTALL_RENDER_GLOBAL, "nativeInstallRenderGlobal"),
    (tag::ENTRY, entry::WINDOW_MESSAGE, "windowMessage"),
    (tag::ENTRY, entry::SWAP_BUFFERS, "swapBuffers"),
    (tag::CLOCK, clock::TICK_COUNT, "GetTickCount64"),
    (tag::CLOCK, clock::PERF_COUNTER, "QueryPerformanceCounter"),
    (tag::CLOCK, clock::PERF_FREQUENCY, "QueryPerformanceFrequency"),
    (tag::CLOCK, clock::TIME, "time"),
    (tag::CLOCK, clock::LOCAL_TIME, "localtime"),
    (tag::CLOCK, clock::EPOCH_MS, "epochNowMs"),
    (tag::CLOCK, clock::STEADY, "steady_clock"),
    (tag::WIN, win::WINDOW_FROM_DC, "WindowFromDC"),
    (tag::WIN, win::CLIENT_RECT, "GetClientRect"),
    (tag::WIN, win::MAP_VIRTUAL_KEY, "MapVirtualKey"),
    (tag::WIN, win::KEY_STATE, "GetKeyState"),
    (tag::WIN, win::KEY_NAME, "keyName"),
    (tag::WIN, win::SET_CURSOR, "SetCursor"),
    (tag::WIN, win::SHELL_OPEN, "ShellExecute"),
    (tag::FILE, file::REPLACE, "file.replace"),
    (tag::FILE, file::APPEND, "file.append"),
    (tag::PLATFORM, platform::PUMP_INFLIGHT, "pumpInflight"),
    (tag::PLATFORM, platform::SIGNAL_LAUNCHER, "signalLauncher"),
    (tag::PLATFORM, platform::PRESENT_HOOK_SLOTS, "presentHookSlots"),
    (tag::PLATFORM, platform::WINDOW_HOOK_ACTIVE, "windowHookActive"),
    (tag::PLATFORM, platform::CLAIM_RUNTIME, "claimRuntime"),
    (tag::PLATFORM, platform::FIND_GAME_WINDOW, "findGameWindow"),
    (tag::PLATFORM, platform::INSTALL_HOOKS, "installHooks"),
    (tag::PLATFORM, platform::ENSURE_HOOKS, "ensureHooks"),
    (tag::PLATFORM, platform::HTTP_GET, "httpGet"),
    (tag::PLATFORM, platform::ADD_SHUTDOWN_HOOK, "addShutdownHook"),
    (tag::LOG, log::WRITE, "log.write"),
];

pub fn name(tag: u8, op: u16) -> Option<&'static str> {
    OPS.iter().find(|(t, o, _)| *t == tag && *o == op).map(|(_, _, n)| *n)
}

/// Masks the Bordic key in a request URL (`key=` up to the next `&`), as the services script does
/// (P9_PLAN.md D15).
pub fn mask_url(url: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(url.len());
    let mut i = 0;
    while i < url.len() {
        if url[i..].starts_with(b"key=") {
            out.extend_from_slice(b"key=<masked>");
            i += 4;
            while i < url.len() && url[i] != b'&' {
                i += 1;
            }
            continue;
        }
        out.push(url[i]);
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn codes_are_unique() {
        let mut seen = std::collections::HashSet::new();
        for (t, o, n) in super::OPS {
            assert!(seen.insert((*t, *o)), "{n}");
        }
    }

    #[test]
    fn masks_the_key() {
        assert_eq!(super::mask_url(b"https://b/x?key=SECRET&value=1"), b"https://b/x?key=<masked>&value=1");
        assert_eq!(super::mask_url(b"https://b/x?key=SECRET"), b"https://b/x?key=<masked>");
        assert_eq!(super::mask_url(b"https://m/p/abc"), b"https://m/p/abc");
    }
}
