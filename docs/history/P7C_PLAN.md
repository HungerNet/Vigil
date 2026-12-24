# P7C — Pages, HUD, shell and the UI switch (plan)

Subphase P7C of [RUST_PLAN.md](RUST_PLAN.md) §7 (the P7 split: [P7_PLAN.md](P7_PLAN.md) §2.3). Written
before any code of this pass, after an audit of the completed P7B work and of everything the C++ UI
still is and reads (§1), as RUST_PLAN §11.2 requires. **P8, P9 and P10 are not part of this pass.**

| | |
|---|---|
| **Scope (RUST_PLAN §7)** | "Every page, the HUD, onboarding, the app shell, records/search/suspicion; the data boundary (the Rust UI reads the Rust engine and services directly; settings registry, marks store and saved profiles as P7C's audit decides); the Rust UI drives with the C++ UI as a hidden fallback for one release, then the C++ UI, the engine model and the views are removed" |
| **Exit criteria (RUST_PLAN §7)** | "Every page, workflow, setting, export/import path, search path and shell action available in the Rust UI; keyboard and accessibility behavior preserved; page screenshots reviewed on every page × 3 themes × 2 scales; live checklist (L14–L16 and a UI item) green; no regression for one release; C++ UI removed. Visual and layout differences are acceptable, including intentional improvements, when functionality, accessibility, workflow, readability and visual identity are preserved." |
| **This pass** | **The switch step** (§2–§8): the whole UI ported onto `vigil-ui`; in `Vigil.dll` the Rust UI drives and the C++ UI is the hidden fallback (and the take-over partner). The removal of the C++ UI, the engine model and the views is the **P7C completion**, one release later (RUST_PLAN §11.4), after the live item L26 |
| **Nature** | A behavior-preserving migration, not a pixel-parity exercise. Functionality, accessibility, workflows, settings, imports/exports, search and shell behavior are preserved exactly; presentation may differ where that is an improvement. The port is nevertheless written expression for expression (§2.2), because that is the fastest way to a correct port *and* turns screenshot review into an automatic regression detector: wherever the two UIs see the same data, every pixel that differs is a finding to classify |
| **Constraints** | No C++ UI code removed (§11.4). Every file format unchanged (marks, settings, saved and exported profiles, traces). The C ABI gains functions and structs: **ABI 5** (§11.5). Every Rust entry point catches panics; a panic never crosses into the game and never leaves the game's GL state changed (§2.9). The engine, the services and their instruments are untouched. No threshold changes |
| **Baseline** | The working tree as P7B left it (P7A completion + P7B, uncommitted; `1.0-dev.23` + the completion), built in the scratchpad with the CI configuration (`/W4 /WX`, DLL, launcher, preview, `-DVIGIL_BUILD_RUST=ON`), one configure. Its gate (CTest 17/17) is re-run first; its `Vigil.dll` is the reference for V12 and its `VigilPreview` for V13 |

---

## 1. Audit

### 1.1 P7B, re-checked

P7B is complete per [docs/history/RUST_P7B_REPORT.md](RUST_P7B_REPORT.md). Its claims are re-run on the
baseline before anything changes: CTest 17/17 (including `toolkit_parity`: 10 scenes × 9 themes ×
2 scales, 0 differing bytes; `ui_fixtures`; `test_parity` with `ui_logic`), `VigilParity` digest
`BD8432B1…`, golden replay, `--self-check`, `cargo fmt`/`clippy -D warnings`, `validate_repo`. What
P7C inherits from P7B:

| P7B left | P7C uses it as |
|---|---|
| `vigil-ui`: renderer, fonts, themes, icons, motion, sounds, widgets with focus and numeric entry — proven to draw the C++ toolkit's pixels | The visual foundation. Nothing below the pages is re-proven; `toolkit_parity` keeps guarding it |
| Deferred to P7C (P7B D5): `settingRow`, `settingRowHeight`, `keyConflict`, `formatSettingValue`, `copyToClipboard` | Ported here (they draw registry settings and touch the clipboard) |
| `ui_logic`'s *uncertain finding language* host-only (the concern language is `suspicion.*`) | Mirrored here: the test parity matrix has no host-only UI test left |
| `vigil-ui` embeds the four Inter fonts with `include_bytes!` (1.64 MB) | `Vigil.dll` already carries them as resources (`resources.h`): the Rust UI must not embed them a second time (D11) |
| `vigil-ui` global state: atomics and `static Mutex` (theme, motion, sound cache, GL extension table), no `thread_local!` | No TLS callback can appear when it is linked into the DLL (checked, V12) |

### 1.2 What the C++ UI is

| Part | Files | Lines | What it does |
|---|---|---|---|
| Shell | `app.{h,cpp}`, `pages.h` | 1 121 | Menu lifecycle (open/close animations, activation, deep links, preview options), interface scale (window-relative, user scale applied when no drag is in progress, 1/20 steps, settle animation), the rail (groups, glide indicator, unseen badge with pulse, health card → Status), the top bar (Back, breadcrumb, search field, Ctrl K keycaps, Close), page transitions, alert intake (unseen players, toasts, sounds, match cleanup on scene change), the match briefing timer, keyboard routing (Tab/Shift+Tab, Ctrl+1…7, Ctrl+K, `/`, Backspace = Back, Escape layering popup → field → search → onboarding → menu), history (32 entries), registration of the UI settings (theme, accent, scale, motion, contrast, focus ring, sounds, blur, notifications, briefing, menu key, onboarded, theme editor) and of the utility and identity settings |
| Common | `page_common.cpp` | 279 | Titles/sections/purposes/icons of pages, health (Active / Standing by / Degraded / Paused with issues), `liveConfig` (the registry's values as an `EngineConfig`, cached per revision), check and category icons, "ago" labels, page header, sorted players, sparkline, trend label, the player avatar (halo), presence label, key labels |
| Overview | `page_overview.cpp` | 245 | Health hero, session numbers, players worth attention, recent detections, quick actions |
| Players | `page_players.cpp` | 1 197 | Roster (scopes this game / session / marked / nicked, sort suspicion / recent / name, search filter, "Earlier this session", NPC footer, arrow-key selection), the profile header (halo, presence, marks chips, Watch / Confirm popover with reasons / More menu: exempt, remove mark, report, copy name/uuid, save, export), tabs Summary, Behavior, Identity (skin and number denickers, lookup button, copy candidate) |
| Evidence | `page_evidence.cpp` | 459 | Timeline (window 1/5/15 min / session, filter by check), observation list, inspector (reasoning / debug, details disclosure) |
| Records | `page_records.cpp` | 677 | Tabs Confirmed / Watching / Exempt / Saved, search, "Add player" picker (suggestions from the session or any valid username), mark actions (watch, confirm, exempt, remove, open live), saved profiles (open read-only in the profile tabs, note, export, delete, open live player), import (clipboard `CF_HDROP` / path / JSON text / imports folder), action banner, arrow keys and Enter |
| Checks | `page_checks.cpp` | 354 | Check list with search, per check: enable, preset (Relaxed / Balanced / Strict), indicators with weights, parameters (setting rows), reset, signals it depends on |
| Utilities | `page_utilities.cpp` | 222 | Auto Who, Fast Buy, Party Detector, Party Queue Detector cards (toggle, key, contextual status from the live state, activity), identity tools card |
| Settings | `page_settings.cpp` | 487 | Sections (General, Alerts, Appearance incl. the theme editor, Accessibility, Keybinds, Records…, Advanced toggle per group), generated setting rows with deep-link flash, data folder, new session, records counts |
| Status | `page_status.cpp` | 569 | Runtime health, hooks, signals, bindings, engine, services, trace recording (start/stop, folder), Diagnostics card with the copyable report (no player names) |
| HUD | `hud.{h,cpp}` | 453 | Detection notifications (folding per player, life by severity, 4 positions, springs), activation card, notices (hotkey toggles), the match briefing card |
| Onboarding | `onboarding.cpp` | 277 | First-run introduction (steps, arrows, Enter, Escape marks it seen) |
| Search | `search.cpp` | 378 | Global palette: players (session, marks, saved, identity names), checks, settings (reveal), pages, actions (new session, open folders); ranking; arrows/Enter/Escape |
| UI services | `records.{h,cpp}`, `suspicion.{h,cpp}` | 600 | Save/export/import of profiles with identity fields; clipboard import; the suspicion language (tiers, glyphs, concern sentences, briefing) |
| **Total** | 20 files | **≈ 7 300** | (the toolkit, ≈ 3 400 lines, was P7B) |

**Inventory method (the exit criterion's "every …").** The functional inventory — every page, tab,
overlay, control and its action, every setting row, every export/import path, every search result
kind and every shell action and key — is extracted from the C++ source while it is ported and
recorded in the report as a checklist (§1 of the report), each line with the instrument that proves the
Rust UI has it (a page-parity view, a workflow, a keyboard trace or a test). Controls found by the
audit: 9 pages and overlays, 4 profile tabs, 4 records tabs, 33 labelled actions, 16 key bindings
(Tab, Shift+Tab, Ctrl+1…7, Ctrl+K, `/`, Backspace, Escape, arrows and Enter in Players, Records,
search and onboarding), 5 sounds (Notify, Briefing, Confirm, Saved, Error).

### 1.3 What the C++ UI reads and edits (the data boundary)

| Data | Today (C++ UI) | Owner after P7C |
|---|---|---|
| Engine state (session, records, evidence, alerts, match, checks' declarations, stats, filtered entities, debug lines) | The engine model (`detection::Engine`, the view of the Rust engine, checked by digest after every call) | **The Rust engine itself** (D3) |
| The user's marks | Edited in the view; the host pushes them to the Rust engine at its next call (`pushMarks`); in Unavailable/Stopped the view's marks store writes the file | **The Rust engine's marks** (D4); without an engine, the Rust UI's own marks store (D5) |
| Engine parameters as the user set them (`liveConfig`) | `ConfigCache` over the registry | Built in Rust from the registry's values and the Rust engine's schema (D6) |
| Settings (≈ 230 declarations: engine parameters, UI, utilities, identity, runtime) | `core/settings` registry, bound into widgets by `Setting*` | **Stays C++** (D7): the Rust UI reads and writes it through the settings bridge |
| Saved profiles (save, list, note, export, delete, import) | `RecordsService` over the C++ `SnapshotStore` | **`vigil_detection::snapshot::SnapshotStore`** (D8), byte-identical files (proven in P3B; V7 again) |
| Identity profiles, statistics, nicked list, skin lookup request | `identity::Service::instance()` (the façade's checked view of the Rust service) | **Through the services driver** (D9) |
| Utilities' activity log and live state | `utilities::Activity`, `liveState()` (C++, written by the runtime) | **Stays C++** (D10), read through the host |
| Runtime status, trace info, data folder, Hypixel, signal summary, faces | `ui::Host` (virtual calls) | The host, through callbacks (D10) |
| Actions: report, open folder, new session, trace recording | `ui::Host` | The host, through callbacks (D10) |
| Clipboard (copy text; import `CF_HDROP` / text), `PlaySound`, GL, GDI | Win32 in `widgets.cpp`, `records.cpp`, `sound.cpp`, `gfx.cpp`, `font.cpp` | `vigil-ui`'s `sys` module (D11) |
| Local time (profile ids, clock labels) | `localtime_s` | The CRT's `localtime_s` bound in `sys` (D11) |

### 1.4 What else in C++ depends on the UI

| Dependency | Where | Consequence |
|---|---|---|
| `ui::App::instance()` — lifecycle, input, render, notify, deep links | `game/runtime.cpp` (14 call sites), `tools/preview` | Goes through the **UI driver** (§2.4), which picks the Rust UI or the C++ UI |
| `ui::theme()` — nametag outline colors | `runtime.cpp` `onRenderEntities` | The C++ theme state is applied by the C++ App's render; with the Rust UI driving it must still follow the settings: the driver applies the C++ theme each frame (`App::syncTheme`, no drawing) — B3 |
| `ui::buildBriefing`, `tierOf`, `tierGlyph`, glyph constants — chat briefing and chat alerts | `runtime.cpp` | Runtime code (P9); keeps using the C++ `suspicion.*`, which stays until the completion moves it (the Rust twin is proven equal, V8) |
| `ui::keyName` | `runtime.cpp` | Pure, stays |
| Settings registration of UI, utility and identity settings | `App::initialize` | Unchanged: the C++ App is initialized in both modes (it registers the settings and is the ready fallback) |

### 1.5 Findings

| # | Finding | Consequence |
|---|---|---|
| B1 | `App::setEngine` is called after a Rust engine restart "so the UI's alert cursor restarts", but it only replaces the pointer: the fresh engine's alerts start at sequence 1, and the UI ignores every alert until the sequence passes the old engine's (no toast, no unseen badge). The runtime's chat alerts do it right (`alertSeq_ = min(alertSeq_, engine.alertSeq())`) | **Fixed in both UIs** (a failure-path defect, one line each; the C++ fallback must behave like the driver it stands in for). Test: a restart in the preview harness; falsified |
| B2 | Identity: the services driver owns the Rust identity handle (generation, shared lock, restart and stop on any thread's failure); reading the handle from the UI would race a restart | D9: the Rust UI reads identity through the driver's façade — the checked copy of the Rust state, digest-equal on every section — and requests lookups through it |
| B3 | Nametag colors come from the C++ theme state, which only the C++ App's render updates | The driver applies the C++ theme every frame in Rust mode (no drawing) |
| B4 | The engine handle is replaced only inside host calls, on the client thread; the window procedure, the pump and `SwapBuffers` all run on that thread | The Rust UI may borrow the Rust engine for the duration of its frame (D3) |
| B5 | `Host::newSession` and `reportPlayer` already only queue (the pump runs them); `setTraceRecording` touches no engine; `openFolder` is `ShellExecute` | Host callbacks are safe inside the Rust UI's frame; none re-enters the engine |
| B6 | In the Stopped state (two engine failures in one game start) the C++ UI keeps showing the stopped engine's last session; the Rust UI cannot read a destroyed (possibly poisoned) engine | D5: without a running engine the Rust UI shows the marks (Records work, edits saved) and an empty session — what Restarted already does (a fresh session) and what Unavailable shows. Recorded as an intended difference of a failure path; no user data is lost |
| B7 | The C++ preview's simulation reads the wall clock (`qpcMs`) and the engine's epoch clock is the system clock: two runs differ in clock-driven regions (P7B V6) | V1 renders **both UIs in one process from the same frames**, so these differences cannot appear (§3.1) |

## 2. Design

### 2.1 Where the code goes

| Part | Where |
|---|---|
| Pages, HUD, shell, onboarding, search, records, suspicion; the setting rows and the clipboard deferred by P7B | New crate **`rust/crates/vigil-app`** (depends on `vigil-ui`, `vigil-detection`, `vigil-formats`, `vigil-services`); safe code only (`unsafe_code = "forbid"`) |
| `settingRow` and friends, `copyToClipboard`, clipboard reading, `localtime_s` | `vigil-ui` (`widgets`, `sys`) — the toolkit and its bindings, as in C++ |
| The ABI of the UI | `vigil-ffi` (`abi.rs`: `vigil_rs_ui_*`, ABI 5); `vigil-ffi` gains `vigil-app` as a dependency, so `vigil_rs.lib` and `Vigil.dll` now contain the Rust UI |
| The C++ side of the switch | `src/shadow/rust_ui.{h,cpp}` (the ABI wrapper and the host bridge) and `src/shadow/ui_driver.{h,cpp}` (modes, take-over, status); `vigil_rs.h` |
| Runtime, preview | `runtime.cpp` and `tools/preview/preview.cpp` call the UI driver instead of `ui::App` |

### 2.2 The port

Expression for expression from `src/ui`, as P7B's toolkit was: the same layout arithmetic, the same
ids (`hashId`, `mixId`), the same strings, the same order of drawing and of control registration (the
focus order), the C++ semantics where Rust's differ (`cpp.rs`: `std::max`/`min`/`clamp`, truncation;
MSVC `std::sort` from `vigil-detection::msvcsort` wherever the C++ sorts; UCRT `printf` for every
number formatted). Strings are bytes (`Text`), as in the engine. **No intentional visual change is
planned**: the pages are kept as they are, so that every difference V1 finds is either a port defect
(fixed) or a necessary difference (classified). Improvements the port makes obvious are listed in the
report for a later pass, not mixed into this one.

### 2.3 Modes

| Mode | When | Draws | Beside it |
|---|---|---|---|
| **Rust** (default) | `diagnostics.cppUi` off | The Rust UI (menu and HUD) | The C++ App, initialized (settings registered), not drawing; its theme applied each frame (B3) |
| **C++** (fallback, hidden) | `diagnostics.cppUi` on | The C++ UI, exactly as in the baseline | — |
| **Took over** | A Rust UI failure in Rust mode | The C++ UI for the rest of the game start | — |

`diagnostics.cppUi` is hidden (no group), read at start, kept in `config.json`, documented by the live
checklist. The take-over is the P7A pattern: the fallback is also the take-over partner, so a Rust
defect can never leave the user without an interface.

### 2.4 The UI driver

`shadow::UiDriver` has `ui::App`'s public interface (lifecycle, deep links, input, cursor, text input
state, render, notify, activation, release) and forwards to the Rust UI or the C++ App. It owns the
Rust UI handle and the host bridge (`rust_ui.*`), passes the engine handle and its generation to every
Rust frame, counts frames and time, and reports its status to Diagnostics. Input is forwarded to the
mode that draws; the C++ App's `syncTheme` runs in Rust mode.

### 2.5 The C ABI: version 5

| Addition | Purpose |
|---|---|
| `VigilRsUiHost` (context; `query`, `action`, `settings_*` callbacks; the four font resources; version and build strings) | Everything the Rust UI reads or does outside Rust; in the layout digest |
| `vigil_rs_ui_new / _free` | The handle (client thread only) |
| `vigil_rs_ui_render(ui, engine, generation, width, height, now_ms, in_game_hud)` | One frame: the Rust UI borrows the engine handle (null without a running engine) for the frame |
| `vigil_rs_ui_input(ui, kind, a, b, c, d)` | Mouse move, button, wheel, character, key |
| `vigil_rs_ui_command(ui, kind, s1, s2, s3, s4)` | Open, request close, force close, acknowledge closed, focus player, open to, open search, preview option, activation, notify, release graphics |
| `vigil_rs_ui_state(ui, out)` | Open, close finished, cursor, text input active, frames |
| `vigil_rs_ui_trace(ui, out)` | The test harness's probes: the focus order and focused rectangle, the search results, the current page/tab/selection |
| `vigil_rs_ui_message`, `vigil_rs_ui_selftest_panic` | Failure message; fault injection for the take-over tests |
| `vigil_rs_out_put(out, bytes)` | A callback's answer, copied into Rust (nothing freed across the boundary; the P7A pattern) |

Every ABI 4 function and struct is unchanged; `BUILD_INFO` "C ABI 5". Host answers are a small
length-prefixed binary record format (`wire`, one writer in C++, one reader in Rust, each bounded and
fuzzed with hostile records).

### 2.6 Data boundary decisions

| # | Decision | Why |
|---|---|---|
| D3 | **The Rust UI reads the Rust engine directly**: each frame borrows the engine inside the handle the host passes (null when the engine is not running). The view and the engine model stay for the C++ fallback and the runtime until the completion | RUST_PLAN's stated boundary; B4 makes it safe; no copy, no second decoder |
| D4 | **Marks edits go to the Rust engine's marks** — collected during the frame and applied after it, in their own panic guard (a panic there poisons the engine handle like any engine call; a panic in the frame poisons only the UI). The Rust marks save the file as every change does; the next host call's view update brings them to the view (`syncView` already accepts marks that arrive from Rust) | One writer (the Rust engine), as today; the host's digest checks keep proving view = engine (V6: no repair is ever counted) |
| D5 | **Without a running engine** (Unavailable, Stopped) the Rust UI keeps its own marks store on the marks file (loaded, saved on every edit) and an empty session | Records keep working, as in C++; B6 |
| D6 | `liveConfig` in Rust: the registry's values (through the bridge) as an `EngineConfig` of the Rust engine's schema, rebuilt only when the registry's revision changes | The C++ `ConfigCache` rule |
| D7 | **The settings registry stays C++** for this pass; the Rust UI reaches it through a bridge: the declarations once (key, label, tooltip, warning, group, type, range, choices, advanced, deferred, defaults), the values re-read when the registry's revision changes, writes through `Setting::set` / `setText` / `reset` (so clamping, snapping, revision and the 1 s save stay C++), warning predicates evaluated by C++ | `core/settings` is cross-cutting (runtime, utilities, identity, engine binding, launcher); moving it is platform work (P9). The bridge is narrow and keeps one source of truth |
| D8 | **Saved profiles**: the Rust UI owns a `vigil_detection::snapshot::SnapshotStore` on the same three folders, with the CRT's local time; identity fields from D9 | P3B proved its files byte-identical to C++'s; V7 proves the Rust UI's save, export and import again end to end |
| D9 | **Identity** through the services driver's façade (find, find by name, nicked, stats; request a lookup) | B2. The data is the Rust state (checked on every section); the lifecycle stays with the driver until it moves (P9/P10) |
| D10 | **Host**: `query` (runtime status, trace info, data folder, Hypixel, signal summary, activity, live state, marks path, face of a player) and `action` (report, open folder, new session, trace recording, log line) | B5 |
| D11 | **Platform pieces in `vigil-ui`'s `sys`**: clipboard text (copy), clipboard import (`CF_HDROP` with the ANSI conversion the C++ uses, then text), `localtime_s`. **Fonts** come from the host (the DLL's resources) through `VigilRsUiHost`; the embedded copies stay only in the Rust preview and tests (a `vigil-ui` feature) | One copy of each font in the DLL; the size and the binary's shape stay reasonable (RUST_PLAN §9, antivirus heuristics) |

### 2.7 Threads

All on the client thread (B4): the window procedure, the pump, `SwapBuffers`. The Rust UI handle is not
`Sync`; the driver asserts the thread in debug builds. Host callbacks never call back into the Rust UI.
No new thread.

### 2.8 Failures and take-over

| Event | What happens |
|---|---|
| A caught panic or refusal in a Rust UI call | **Take-over**: the driver frees the Rust UI, the C++ App draws from the next frame (menu closed — the user reopens it; the HUD continues), once per game start; Diagnostics "C++ · took over from Rust"; `runtime.log` names the reason |
| A panic while applying marks edits | The engine handle is poisoned: the host's next call restarts the engine (P5 rules); the UI continues |
| The Rust UI cannot start | C++ draws (Diagnostics "C++ · Rust could not start") |

### 2.9 GL state

The Rust renderer saves and restores the GL state around its frame as the C++ renderer does (P7B,
`gfx`). A panic inside a frame unwinds through a guard that pops exactly what `begin` pushed (attribute
and matrix stacks, bound texture, program, framebuffer, viewport), so the game's GL state after a
caught panic equals its state before the frame (V5 measures every piece).

### 2.10 Cost

RUST_PLAN §8: "UI frame time ≤ C++". Measured per page in the preview (CPU time of `render`, both UIs,
alternating runs, best of N) and in the closed-menu HUD path.

## 3. Validation

| # | Requirement | Instrument |
|---|---|---|
| V1 | **Page parity** — every page, tab, overlay and state drawn by the Rust UI as by the C++ UI | `VigilPreview --compare`: both UIs in one process, from the same engine state and the same frames and input, each into its own framebuffer; differing pixels counted. **≈ 40 views** (every page; every profile tab; every records tab incl. a saved profile; the Status card scrolled to Diagnostics; search with each result kind; onboarding steps; the confirm popover, the More menu, the add-player picker, the Advanced toggle; dropdown open; a typed number; hover and focus states; the HUD: toast, folded toast, activation, notice, briefing; the menu opening and closing mid-animation) **× all 9 themes × 2 scales** (the criterion: 3 × 2), plus the theme editor (Custom) and higher contrast. Expected 0; every difference is classified in the report (intended / regression) and every regression is fixed. `tools/ci/page_parity.py`, CTest `page_parity` (skip 77 without FBOs, as `toolkit_parity`) |
| V2 | **Workflows** — the mutating actions do the same thing | Scripted workflows run on each UI separately (`VigilPreview --ui cpp|rust --script`), the results compared: watch, confirm with reasons, unconfirm, exempt, remove, add by name, note → `marks.json` identical (mark times masked); every setting kind changed through its row, a key rebound with a conflict, presets, reset → `config.json` identical; save, export, delete, note, import (file on the clipboard, a path, JSON text, the imports folder, a refused file) → the profiles/exports/imports folders identical (save time masked); new session, trace start/stop, open folder, report → the host's action log identical |
| V3 | **Keyboard and accessibility** | Focus traces from both UIs (`vigil_rs_ui_trace` / the C++ twin): Tab ×N and Shift+Tab ×N on every page and overlay — the sequence of focused rectangles identical and wrapping; Ctrl+1…7, Ctrl+K, `/`, Backspace, Escape layering (popup → field → search → onboarding → menu), arrows and Enter in Players, Records, search, onboarding, sliders and dropdowns; the focus-ring setting and higher contrast; key capture of a binding. Pixel captures of the ring in V1 |
| V4 | **Search** | Both UIs' result lists (kind, title, subtitle, order) for a corpus of queries (players by name and uuid prefix, nicks and real names, marks added by name, saved profiles, checks, settings by label and key, pages, actions, empty, hostile) — identical; Enter on each kind lands on the same page/selection |
| V5 | **Switch, fallback, take-over** | Preview and C++ tests through the driver: Rust mode draws Rust; `diagnostics.cppUi` draws C++; a panic injected in a frame, in input, in a command and in the marks application → take-over (C++ draws the next frame; Diagnostics says so; GL state after the panicked frame equal to before: matrix and attribute stack depths, bound texture/program/framebuffer, viewport, blend, scissor); the marks panic restarts the engine and nothing else |
| V6 | **Data boundary** | During V1–V3 the engine host counts **0 view repairs** (marks edits made by the Rust UI reach the view through ordinary updates); `liveConfig` equal to the C++ one after every settings change in V2; the Rust UI reads identity equal to the façade; Unavailable and Stopped: Records work, edits saved |
| V7 | **Files** | A profile saved, exported and imported by the Rust UI is byte-identical to the C++ UI's (save time masked); the clipboard import paths of V2 |
| V8 | **Tests mirrored** | `ui_logic` complete: *uncertain finding language* mirrored (no host-only UI test); suspicion, briefing, labels and health as Rust unit tests against C++ fixtures (`VigilUiFixtures` writes them); test parity green |
| V9 | **B1** | A Rust engine restart in the preview: both UIs toast the fresh engine's first alert (before the fix, neither did); falsified |
| V10 | **Robustness** | Hostile host records (`wire`: truncated, oversized, wrong counts) refused without panic (fuzz-style tests); every ABI 5 entry point with null and bad arguments; a hostile saved profile and marks file shown without panic |
| V11 | **Cost** | UI frame time per page and the HUD path: Rust ≤ C++ (+ measurement noise, documented) |
| V12 | **Binary** | "C ABI 5"; `Vigil.dll` size and imports compared with the baseline, every new import classified; static TLS and **no TLS callback**; the fonts once |
| V13 | **Nothing else changes** | The engine and services instruments (`engine_parity`, `services_parity`, `services_mode`, `test_parity`, `VigilParity` digest, golden replay); with `diagnostics.cppUi` on, `VigilPreview` pages equal the baseline's (noise mask) |
| V14 | **Gates** | Full CTest; `/W4 /WX`; `cargo fmt --check`, `clippy --all-targets -D warnings`; `unsafe` only in `vigil-ui::sys` and `vigil-ffi::abi`; `--self-check`; `validate_repo` |
| V15 | **Falsification** | ≥ 10 faults (§4), each caught by the instrument named |

### 3.1 Why V1 compares in one process

Two UIs in one process, each drawing the same frame into its own framebuffer, read the same engine
state (the C++ UI the view, the Rust UI the engine — equal by the host's digests), the same settings,
the same clock value and the same input. Run-to-run noise (B7) cannot occur, so the tolerance can be
**0** and every differing pixel means something. Mutating workflows cannot run this way (both UIs would
perform the action), so V2 runs them separately and compares their *results*.

## 4. Falsification

Each fault planted in a sandbox copy, the instrument run, the fault reverted:

1. The roster sorts with Rust's stable sort instead of MSVC's (`sortedPlayers`) → V1 Players (equal
   suspicion order).
2. A Tab-order change: the top bar's search field registered after Close → V3.
3. Escape closes the menu before a popup → V3.
4. The search ranks a setting above an exact player name → V4.
5. Confirm writes the reasons in reverse → V2 `marks.json`.
6. A setting row writes the unclamped value (bypassing `Setting::set`) → V2 `config.json`.
7. The saved profile omits the identity fields → V7.
8. The marks edits applied before instead of after the frame read → V1/V2 or V6 (a repair).
9. The GL guard skips the attribute stack → V5.
10. The take-over not triggered on a panic in input → V5.
11. B1's fix reverted → V9.
12. The HUD toast life ignores the severity → V1 HUD.

## 5. Work plan

1. **Baseline** gate (§1.1) and baseline captures.
2. **`vigil-ui`**: setting rows, key conflicts, value formatting, clipboard, `localtime_s`, the font
   source, the GL panic guard.
3. **`vigil-app`**: the host interface and `wire`, the settings cache and `liveConfig`, the data access
   (engine, standby marks, identity, snapshot store); `suspicion`, `page_common`, the shell, then the
   pages (Overview, Players, Evidence, Records, Checks, Utilities, Settings, Status), search, onboarding,
   the HUD.
4. **`vigil-ffi`**: ABI 5 and its tests.
5. **C++**: `rust_ui.*`, `ui_driver.*`, `vigil_rs.h`; `App::syncTheme`, B1; the runtime and the
   preview through the driver; Diagnostics *Interface* row and the report's section; the preview's
   `--ui`, `--compare`, `--script`, the C++ trace twin.
6. **Instruments**: `page_parity.py` (+ CTest), workflows, focus traces, search corpus, take-over
   tests, fixtures for V8; CI.
7. **Iterate V1–V4 to zero unexplained differences**, then V5–V13, falsification, the final gate on a
   fresh copy.
8. **Docs** (§6).

## 6. Documentation

| Document | Change |
|---|---|
| `docs/history/RUST_P7C_REPORT.md` | New: the report of this pass (the inventory checklist, results, classification of every difference, falsification, deviations) |
| RUST_PLAN | Status; §6.2 (the crate, ABI 5), §6.3 (the UI switch); §7 (P7C switch done, live pending); §8 (verified in P7C); §10.11 |
| ARCHITECTURE | Layers, data flow, the UI driver, boundaries, modes |
| VALIDATION | Suites, §15 (page parity, workflows, keyboard traces) |
| LIVE_VALIDATION | New **L26** (the Rust UI drives); L14–L16 re-run on it; checklist; §6.6 |
| TECH_DEBT | The settings bridge (registry still C++), identity through the façade, the C++ UI and views until the completion, the Stopped-state difference (B6), improvement candidates |
| README, rust/README | Modes, tools, crates |

### 6.1 Live (after the pass): L26

In the release that carries the switch, every session of the checklist on the Rust UI: Diagnostics
*Interface* "Rust · N frames"; every page opened, the roster and a profile (each tab), Records (add by
name, confirm, save, export, import from the clipboard — L16), Checks (a preset, a parameter), Settings
(theme, scale, a key), search, onboarding (reset `ui.onboarded`), notifications and the briefing in a
match; keyboard (L14) and sounds (L15) as their items say; frame rate as before. Once, the fallback
(`"diagnostics.cppUi": true`) reads "C++ · fallback". L25 (the services) is still pending and is run in
the same sessions.

## 7. After this pass

1. Release with **L26** (and L25, the usual checklist).
2. **P7C completion** (one release later, no regression reports): remove the C++ UI (pages, HUD, shell,
   toolkit, `RecordsService`), the engine model's state, the views (`view.cpp`, the identity façade's
   copy where nothing else reads it), the fallback mode and `diagnostics.cppUi`; move what the runtime
   still takes from `src/ui` (briefing and tier language, nametag colors) to the Rust side or to the
   runtime; the gallery and page-parity instruments become frozen references, as the engine's and the
   services' did.
   **Corrected by the completion's audit** ([P7C_COMPLETION_PLAN.md](P7C_COMPLETION_PLAN.md) §1–§2,
   §7): this is not one step. The C++ toolkit's drawing core stays for the launcher until P8; the
   engine model and the views stay until the runtime reads the Rust engine (a switch of its own). The
   completion is **P7C-1** (the C++ interface removed — done:
   [report](RUST_P7C_COMPLETION_REPORT.md)), **P7C-2** (the runtime data boundary, live L27) and
   **P7C-3** (the model and the views removed).
3. P8 (launcher) only after P7 is complete.

## 8. Exit criteria

| Criterion | Made precise |
|---|---|
| P7C switch (this pass) | V1–V15 hold: every inventoried page, workflow, setting, export/import path, search path and shell action available in the Rust UI and proven by an instrument; V1 0 unexplained differences on every view × 9 themes × 2 scales (≥ the criterion's 3 × 2) with every difference classified; keyboard and accessibility traces identical; the Rust UI drives in the DLL with the C++ fallback and take-over; falsification recorded; docs updated |
| P7C live (next release) | L26 (with L14–L16 on the Rust UI): no regression for one release |
| P7C complete | Live met and the C++ UI, the engine model and the views removed (§7.2) — L26 met; as corrected, P7C-1 (done), P7C-2 and P7C-3 (P7C_COMPLETION_PLAN §2) |
| P7 complete | P7A, P7B and P7C complete |

**This pass can complete only the switch step.** P7C stays open until L26 and the removal; P7 with it.
P8, P9 and P10 do not begin.
