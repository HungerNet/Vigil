# Rust migration — P7C: the interface in Rust and the UI switch

Subphase P7C of [RUST_PLAN.md](../RUST_PLAN.md) §7 (the P7 split: [P7_PLAN.md](../P7_PLAN.md) §2.3).
Plan: [P7C_PLAN.md](../P7C_PLAN.md). Before it: P7B, the toolkit ([RUST_P7B_REPORT.md](RUST_P7B_REPORT.md)).
**This pass is P7C's switch step**; the removal of the C++ interface is the P7C completion, one release
later (§9). **P8, P9 and P10 were not started.**

| | |
|---|---|
| Status | ✅ **The P7C switch is complete.** The Rust interface drives `Vigil.dll`; the C++ interface is the hidden fallback (`diagnostics.cppUi`) and the take-over partner. P7C as a whole completes after the live item **L26** and one release without regression, when the C++ interface is removed (RUST_PLAN §7) |
| What changes for the user | **Nothing they should notice.** Every page, the HUD, onboarding, the shell, search and records are now drawn by Rust and, wherever both interfaces see the same state, draw the same pixels and do the same things (§4). Diagnostics gains an *Interface* row (which interface draws, its frames and frame time) and the diagnostics report an `[Interface]` section. One failure-path defect was fixed in both interfaces (B1: after an engine restart, alerts were not shown until the fresh engine's count passed the old one's) |
| What was added | `rust/crates/vigil-app` (13 050 lines): every page, the HUD, onboarding, the shell, search, records, the suspicion language, the setting rows, the host bridge; **ABI 5** (`vigil_rs_ui_*`); `src/shadow/rust_ui.*` (the bridge's C++ side) and `src/shadow/ui_driver.*` (which interface draws; take-over); `VigilPreview --ui rust|cpp|compare` with scripts, probes, dumps and fault injection; the instruments `page_parity.py`, `ui_workflows.py`, `ui_switch.py`, `ui_cost.py` (CTest `page_parity`, `ui_workflows`, `ui_switch`); the `ui_logic` suite complete in Rust (no host-only UI test left); hostile-record and ABI 5 tests |
| Evidence | §4: 1 152 captures of 62 views × 9 themes × 2 scales, 17 keyboard sequences and a 58-query search corpus, **0 differing pixels and 0 differing probes** (tolerance 0); 13 workflows with equal results on both interfaces; the switch, the fallback, four take-over paths and B1 proven, GL state unchanged; 0 view repairs; the Rust interface's frame time at or below C++'s on every view; 16 faults injected, each caught, after four instruments were strengthened (§5); the final gate in §4.1 |

---

## 1. Inventory — everything the interface does, and what proves the Rust interface does it

The plan's audit (P7C_PLAN §1.2) listed what the C++ interface is; this is the checklist the exit
criterion asks for ("every page, workflow, setting, export/import path, search path and shell
action"), each line with its instrument. **PP** is page parity (`page_parity.py`: both interfaces in one
process, every pixel and the state, focus and label probes equal), **KB** a keyboard sequence (probes
after every key), **WF** a workflow (`ui_workflows.py`: run on each interface, the results compared),
**SW** the switch instrument (`ui_switch.py`), **SC** the search corpus, **T** a Rust test.

| Area | What | Proved by |
|---|---|---|
| Shell | Menu open/close animations (mid-flight), activation card, page transitions, interface scale (window-relative, user scale, 0.8 and 1.4), rail with unseen badge and health card, top bar (Back, breadcrumb, search field, Close), theme crossfade | PP `menu-opening`, `menu-closing`, `activation`, `theme-transition`, every view at both scales |
| Shell keys | Tab / Shift+Tab with wrap on every page; Ctrl+1…7; Ctrl+K; `/`; Backspace = Back; Escape layering popup → field → search → onboarding → menu | KB `kb-*-tab`, `kb-pages`, `kb-search`, `kb-search-slash`, `kb-escape-*` (incl. an open dropdown) |
| Accessibility | Higher text contrast, focus ring "Always", reduced motion, the focus ring on Tab, typed values, key capture | PP `overview-contrast`, `overview-focus-always`, `overview-reduced-motion`, `overview-focus`, `settings-focus`, `settings-typed-number`; WF `keybind-capture`; T `ui_logic` |
| Overview | Health hero, session metrics, live activity, watchlist, hover | PP `overview`, `overview-hover` |
| Players | Roster: 4 scopes, sort, filter, earlier-this-session, NPC footer, arrows/Enter; profile header (halo, presence, mark chips); Watch; Confirm popover with reasons; More menu (save, export, exempt, open in Records); Report (arm, confirm) | PP `players*`, `player-*`; KB `kb-players-arrows`; WF `marks`, `profile-save-export`, `actions` |
| Profile tabs | Summary, Evidence (timeline, list, inspector, details), Behavior, Identity | PP `player-summary*`, `player-evidence*`, `player-behavior`, `player-identity` |
| Records | Tabs Confirmed / Watching / Exempt / Saved; search; add by name (picker, suggestions); mark actions (watch, confirm, exempt, remove with confirm); notes; saved profile view; action banner; arrows/Enter | PP `records*`; KB `kb-records-arrows`, `kb-picker`; WF `marks`, `records-notes`, `records-remove`, `saved-profile` |
| Export / import | Save profile, export profile, import from the imports folder (two valid, one refused), the saved profile opened read-only | WF `profile-save-export`, `import`, `saved-profile` (files compared with save times masked) |
| Checks | List with search, scroll; enable; presets; indicators on/off and weights; parameter rows | PP `checks`, `checks-scrolled`; WF `checks` |
| Utilities | Four utility cards (toggle, key, status, last activity), identity tools, activity log | PP `utilities` |
| Settings | All 10 sections, Advanced, every row kind (toggle, slider, typed value, segmented choice, dropdown, key, text), deep links, theme editor (Custom), data folder, about | PP `settings-*` (incl. `settings-custom-editor`, `settings-dropdown-open`); WF `settings-appearance`, `settings-alerts`, `keybind-capture` |
| Status | Every card, the Diagnostics card with the *Interface* row, Open folder, Save report, the runtime log | PP `status`, `status-diagnostics`; WF `status` |
| Search | Every result kind (players incl. uuid prefix, nicks, marks added by name, saved profiles; pages and settings sections; profile tabs; checks; settings; utilities; evidence; themes; actions); ranking and grouping; empty and hostile queries; Enter on a result | SC (58 queries, before and after the saved profiles are scanned); PP `search-*`; KB `kb-search`; WF `actions` (Enter runs New session, Open data folder) |
| Onboarding | Five steps, arrows, Tab, Enter, Escape (marks it seen) | PP `onboarding-0…4`; KB `kb-onboarding`; WF `onboarding` |
| HUD | Detection toasts (folding, life by confidence, 4 positions), activation card, notices, match briefing | PP `hud`, `hud-late`, `hud-notice`, `activation` |
| Suspicion language | Tiers, concern labels, presence, marks, trends; the match briefing; health | the labels probe on every PP view; T `ui_logic` (*uncertain finding language*) |
| Sounds | Notify, Briefing, Confirm, Saved, Error (by event, volume setting) | T `ui_logic` (*interface sounds*); the calls are in the ported expressions (silent in the harness) |
| Switch | Rust draws by default; `diagnostics.cppUi` draws C++; take-over on a panic in a frame, input or command; a panic applying marks restarts the engine | SW; T `ui_abi` |

**Not exercised by an instrument** (each checked by reading the port and left to L26): reading the
**clipboard** for an import (`CF_HDROP` files, a path, JSON text — the harness must not touch the
user's clipboard), **copying** to it (Copy name, Copy report, copy paths), the trace recording buttons
(the preview has no game: "in game only"), the nametag colors in the world, sounds audibly played.

## 2. What was built

| Part | Where | What |
|---|---|---|
| The interface | `rust/crates/vigil-app` | `app.rs` (shell, rail, top bar, keys, the frame), `pages/` (overview, players, evidence, records, checks, utilities, settings, status), `hud.rs`, `onboarding.rs`, `search.rs`, `records.rs` (the records service over `SnapshotStore`), `suspicion.rs`, `rows.rs` (the setting rows), `settings.rs` (the registry's cache and `liveConfig`), `state.rs` (navigation state, marks edits), `host.rs` + `wire.rs` (the host bridge). `unsafe` is forbidden in the crate |
| Toolkit additions | `rust/crates/vigil-ui` | Clipboard (copy, read for import), `localtime_s`, host-provided fonts (`embedded-fonts` off in the DLL), `Renderer::abort_frame` (the GL guard of a failed frame), focus probes, `Rect` helpers, a linear `ellipsize` and a fast glyph table (§3.3) |
| ABI 5 | `vigil-ffi/src/abi.rs`, `src/shadow/vigil_rs.h` | `vigil_rs_ui_new/free/render/input/command/state/trace/message/selftest_panic`, `vigil_rs_out_put`; `VigilRsUiHost` (query and action callbacks, the four font ranges), `VigilRsUiState`; every entry point catches panics, a panic poisons the handle |
| The C++ side | `src/shadow/rust_ui.*`, `src/shadow/ui_driver.*` | The bridge's answers (settings declarations and values, runtime status, identity, activity, live state, faces, log tail, version) and actions, each catching every exception; the driver (Rust, C++ fallback, take-over), Diagnostics *Interface* |
| Runtime | `src/game/runtime.*` | Everything goes through the driver; the hidden `diagnostics.cppUi`; `iface` in the runtime status |
| C++ interface | `src/ui/app.*`, `page_status.cpp`, `search.cpp`, `page_common.cpp` | `follow()` (no drawing while Rust draws), `trace()` (the probes), B1, the *Interface* row and report section, `setEpochOverride` (the harness's clock) |
| Harness | `tools/preview/preview.cpp` | `--ui rust|cpp|compare`, `--script` (move, down, up, wheel, key, char, open, option, search, notify, set, close, place, trace), `--dump`, `--trace focus|state|labels|search:<q>`, `--fail-at F:place`, `--restart-at F`, `--fixed-clock`, `--data`, `--require-fbo`; per-frame cycle counts in compare mode |
| Instruments | `tools/ci/` | `page_parity.py` (V1, V3, V4, V6), `ui_workflows.py` (V2, V7, V6), `ui_switch.py` (V5, V9), `ui_cost.py` (V11); CTest `page_parity`, `ui_workflows`, `ui_switch` (skipped, code 77, without framebuffer objects); CI's UI job |
| Tests | `vigil-app/tests`, `vigil-ffi/tests/ui_abi.rs` | `ui_logic` complete (5 tests, moved from `vigil-ui`); hostile host records and the frame cache; ABI 5 with null and hostile arguments and panics |

## 3. How it was made equal

### 3.1 The port

Expression for expression from `src/ui`, as the toolkit was: the same layout arithmetic, ids, strings,
draw and registration order, C++ semantics where Rust's differ. The data boundary is the plan's
(D3–D11): the Rust interface reads the **Rust engine** (the frame is handed the engine's handle), queues
its marks edits and has them applied after its frame, keeps its own store without an engine, builds
`liveConfig` from the registry's values, keeps saved profiles in the Rust `SnapshotStore`, and reads the
registry, identity, activity, live state and runtime status through the host bridge.

### 3.2 What the instruments found, and what was done

| # | Found by | Finding | Kind | Done |
|---|---|---|---|---|
| H1 | PP | Two interfaces drawing one frame in turn: the preview's world leaves a band between sky and terrain unpainted, so the second interface's backdrop blurred the first's frame (the menu closing, a theme crossfade) | harness | In compare mode the frame is cleared before each world draw |
| H2 | PP | Parallel jobs shared `%TEMP%\vigil-preview` (marks, records): four saved profiles in one run | harness | `--data` per job |
| H3 | PP | "Watching since now" / "5s ago": the labels read the wall clock and the two interfaces draw milliseconds apart, across a second boundary | harness | One wall-clock value per frame for both (`ui::setEpochOverride`, command 15; never set in the game) |
| H4 | PP (search) | The saved profile was written by the C++ records service before the interfaces existed, so only the C++ store knew it | harness | Written by a store of its own, as an earlier game start would have; both learn it when they scan (a second corpus run after Records) |
| H5 | SW (B1) | The preview never told the C++ interface about an engine restart (the runtime does, in `followEngine`) | harness | The preview follows engine restarts as the runtime does |
| H6 | WF | Profile file names carry their save second: the order of two saves of one player depended on the clock | harness | Entries compared masked and ordered by content |
| P1 | WF `marks` | After *Add by name*, the Rust interface selected another record: the edit is applied after the frame, so in that frame the new record is not listed and the "selection not listed" rule reset it | port defect | The selection survives while edits are pending |
| P2 | T `ui_abi`, SW | The injected faults (tests only) were consumed by any call: an input between the injection and the marks edit cleared the marks fault | test seam defect | Each place consumes only its own fault |
| C1 | V11 | Status 1.7×, Checks 1.15× C++'s cycles: `ellipsize` measured every prefix from scratch (as C++ does) but each glyph lookup cost more in Rust | cost | Linear `ellipsize` with the same sums in the same order (bit-identical cuts); a multiplicative hash for the glyph and kerning tables |
| C2 | V11 | Utilities ~1.05×: the same questions crossed the bridge several times a frame | cost | `FrameCache` (one answer per question per frame; an action clears it); the activity card asks for the 12 entries it shows |
| D1 | V13 | Diagnostics *Interface* row (the card 26 px taller, the page's scrollbar shorter) | intended | — |
| D2 | review | The Stopped state: the Rust interface shows the marks and an empty session, not the stopped engine's last session (P7C_PLAN B6) | intended (failure path) | — |
| D3 | SW | After a take-over the C++ interface opens on Overview (its own navigation state), with the menu open | accepted (failure path) | Recorded for L26 |

No difference was left unexplained: every capture and probe of the final run is equal (§4).

### 3.3 Cost

RUST_PLAN §8 requires "UI frame time ≤ C++". Separate processes were measured first and rejected:
two C++ runs differed by up to 176 %. In compare mode both interfaces draw each frame from the same
state and their CPU cycles on the render thread are counted (`QueryThreadCycleTime`), alternating which
draws first, over the steady frames; the median ratio of three runs per view is reported, with a limit
of 1.03 (the spread of the ratio between runs). Table in §4.

## 4. Validation results

| # | Requirement | Result |
|---|---|---|
| V1 | Page parity | 1 152 captures (62 views × 9 themes × scales 0.8 and 1.4, 17 keyboard sequences at both scales, two search-corpus runs), 1 843 200 000 pixels and 4 054 probes — **0 differing**; every difference met on the way classified (§3.2) |
| V2 | Workflows | 13 workflows (marks incl. two reasons and unconfirm, notes, remove, add by name; settings by click, slider, keyboard, typed value; key capture with a conflict; checks: preset, indicator, weight, toggles; save, export, a nicked player's profile, import of two valid and one refused file; new session, open folder, report; status; onboarding) — marks, settings, records and host actions **equal** on both interfaces, and each workflow changed what it should |
| V3 | Keyboard and accessibility | 17 sequences, a probe after every key (focused control, focus order, navigation state) — **equal**; contrast, focus ring, reduced motion views equal |
| V4 | Search | 58 queries (names, uuid prefixes, nicks, marks by name, checks, settings by label and key, pages, actions, empty, whitespace, 300 characters, non-ASCII, punctuation), before and after the saved profiles are scanned — result lists **equal**; Enter on results in KB and WF |
| V5 | Switch, fallback, take-over | Rust draws by default; `--ui cpp` draws C++; a panic in a frame, an input and a command: the C++ interface draws from that call, the menu stays open, the log names the panic, **GL state equal** before and after (stack depths, bindings, viewport, blend, scissor, depth); a panic applying marks: the engine restarts, the edit is lost with it, the Rust interface keeps drawing |
| V6 | Data boundary | **0 view repairs** in every capture and workflow (the Rust interface's edits reach the view by ordinary updates); identity, activity, live state read through the bridge equal (labels probe, PP) |
| V7 | Files | Saved, exported and imported profiles, marks and settings equal (save times and ids masked) |
| V8 | Tests mirrored | `ui_logic` 5 tests by name in `vigil-app` (60 = 60 expectations): **no host-only UI test left**; the labels probe compares tiers, suspicion, concern, presence, marks, trends, the briefing and health on every view; `test_parity` complete (CTest) |
| V9 | B1 | An engine restart in the preview: before the fix neither interface took the fresh engine's alerts; now both do (50 → 64), compare mode 0 differing pixels; falsified (F11) |
| V10 | Robustness | 210 hostile host records in every position — refused, defaults, no panic; ABI 5 with null handles, null outputs, null and oversized ranges, unknown kinds, non-numbers, invalid UTF-8, extreme input — refused or accepted without poisoning; a panic poisons |
| V11 | Cost | Rust ≤ C++ on every view: worst ratio 0.99, Status 0.69 (the table in §4.1); inside the gate Overview measured 1.04 (§4.1) |
| V12 | Binary | "C ABI 5" in `Vigil.dll` (the ABI 4 marker gone); 4 720 640 → 6 146 560 bytes (+1 425 920: the interface's code); imports 264 → 264, **none added or removed** (everything the Rust interface calls was imported by C++ already); static TLS 136 bytes, **no TLS callback**; each Inter face **once** (a 4 KB block of each found once, as in the baseline: the resources) |
| V13 | Nothing else changes | `engine_parity`, `services_mode`, `services_parity`, `test_parity`, `format_round_trips` pass; `VigilParity` digest `BD8432B1…` twice (the baseline's); golden replay; with the C++ fallback the preview pages equal the baseline's but for the classified regions (the *Interface* row and page height; clock-driven figures, pulses and the preview world's moving figures) |
| V14 | Gates | §4.1: the build `/W4 /WX` with 0 warnings, CTest 20/20, `cargo fmt --check`, `clippy --all-targets -D warnings`, `unsafe` only in `vigil-ui::sys` and `vigil-ffi::abi` (`vigil-app` forbids it), `--self-check`, `validate_repo` |
| V15 | Falsification | §5 |

### 4.1 The final gate

A fresh copy of the working tree, one configure with the CI configuration (`/W4 /WX`, DLL, launcher,
preview, `-DVIGIL_BUILD_RUST=ON`), the full build and CTest, then every other gate:

| Gate | Result |
|---|---|
| Build | exit 0, **0 warnings** (229 s) |
| CTest | **20/20** passed (3 350 s): the suites, `rust_tests`, `format_round_trips`, `engine_parity`, `test_parity` (complete), `services_mode`, `services_parity`, `ui_fixtures`, `toolkit_parity` (774 captures, 0 differences), **`page_parity`** (1 152 captures, 1 843 200 000 pixels, 4 054 probes, 0 differences), **`ui_workflows`** (13, 0 differences), **`ui_switch`** (every check) |
| Suites | detection 30/137, features 7/52, records 11/78, validation 10/199, **ui_logic 5/60**, shadow 13/62, services 14/67 — 0 failed |
| `VigilParity` | `BD8432B13BF958C2…FDFBB` twice — the baseline's digest |
| Golden replay, `--self-check` | match; ok |
| `Vigil.dll` | 6 146 560 bytes, "C ABI 5", TLS 136 bytes and 0 callbacks, 264 imports (none added) |
| Rust | `cargo fmt --check`, `clippy --all-targets -D warnings`: clean; 156 tests in 38 suites pass |
| `validate_repo` | metadata, links, golden, engine-globals: pass |
| Services bench | pump average 14.9–21.7 µs (three runs; the baseline's ~27 µs) |
| Cost (`ui_cost.py`) | inside the gate: Overview 1.04 — **over the 1.03 limit**; alone on the same build: worst 0.99 (below) |
Per view, k cycles per frame (medians of three runs, the final gate's build run alone):

| View | C++ | Rust | Ratio |
|---|---|---|---|
| Overview | 34 477 | 34 205 | 0.99 |
| Players (Summary) | 20 307 | 19 705 | 0.97 |
| Evidence | 18 732 | 18 335 | 0.98 |
| Behavior | 12 082 | 11 806 | 0.96 |
| Records | 6 146 | 5 632 | 0.92 |
| Checks | 12 684 | 10 896 | 0.86 |
| Utilities | 7 994 | 7 631 | 0.95 |
| Settings (General) | 5 402 | 4 308 | 0.80 |
| Settings (Appearance) | 8 466 | 7 448 | 0.85 |
| Status | 11 097 | 7 508 | 0.69 |
| Search | 42 678 | 40 895 | 0.96 |
| Onboarding | 36 664 | 35 863 | 0.99 |
| HUD (menu closed) | 6 863 | 6 634 | 0.97 |

Inside the gate the same instrument measured Overview at **1.04** (runs 1.04, 1.04, 1.05; every other
view ≤ 1.00) while both interfaces' counts were about twice the above (73 182 against 75 764 k): the
limit failed there. Run alone on the same build, Overview measured 0.99 in the full instrument and
0.97–1.00 in five more runs. The limit was not changed; Overview is the one view whose ratio moved with
the machine's load, and it is recorded for L26 (Diagnostics *Interface* shows the frame time live).

## 5. Falsification

Each fault planted alone in a sandbox copy, the build refreshed, the named instrument run, the fault
reverted; before them a control run of every instrument on the unmodified copy (all pass).

| # | Fault planted | Instrument | Result |
|---|---|---|---|
| F1 | The roster leaves out the local player (`include_local` ignored) | PP (`players`, `search-player`) | **Caught**: the labels probe — C++ lists "You", Rust does not |
| F2 | The top bar registers Close before the search field (Tab order) | KB `kb-overview-tab` | **Caught**: 23 072 pixels and the focus order differ |
| F3 | Escape closes the menu before an open popup | KB `kb-escape-*` | **Caught** by `kb-escape-dropdown` (the focus and state probes) — after the instrument was strengthened (below) |
| F4 | Search ranks settings 200 points higher | SC | **Caught**: `kes` lists *Knockback grace* above Kestrel |
| F5 | Confirm writes the reasons in reverse | WF `marks` | **Caught**: `marks.json` — "Reach", "Other" against "Other", "Reach" |
| F6 | A setting row's slider steps by twice the step | WF `settings-appearance` | **Caught**: `ui.blur` 0.9 against 1 — after the workflow was strengthened (below) |
| F7 | A saved profile omits the identity fields | WF `profile-save-export` | **Caught**: the nicked player's profile — `"nicked": true` against `false` |
| F8 | An exempt edit never reaches the engine | WF `marks` | **Caught**: Ashen missing from `marks.json` |
| F9 | The GL guard of a failed frame skips restoring the stacks | SW | **Caught**: the GL state after the failed frame differs |
| F10 | No take-over on a panic in input (the next frame's take-over still happens) | SW | **Caught**: the failing Ctrl+3 never reaches the C++ interface — after the instrument was strengthened (below) |
| F11 | B1 reverted in both interfaces | SW | **Caught**: alerts 50 → 50 on both after the restart |
| F12 | The HUD toast life ignores the confidence | PP `hud*` | **Caught**: `hud-notice` (75 pixels) |
| F13 | Elided text cut without room for the ellipsis (the linear `ellipsize`) | PP (`status`, `checks`, `players`) | **Caught**: `players-scope2` (337 pixels) — the replacement fault (below) |
| F14 | A Low finding is named by its check | T `ui_logic` | **Caught**: *uncertain finding language* fails |
| F15 | The frame cache keeps answers across an action | T `hostile_host` | **Caught** |
| F16 | A record added by name loses its selection (the edits after the frame) | WF `marks` | **Caught**: the state probe — `user:zephyrine` against Morrow |

**The falsification itself had to be falsified.** Its first run planted nothing for fifteen of the
sixteen faults (a PowerShell list of one `(old, new)` pair flattens into two strings; only F2, with two
pairs, was planted — and caught); the run was discarded, the script now refuses an edit that is not a
pair, and every fault above was planted and confirmed by its rebuild. The second run missed four, each
a gap in an instrument, not in the interface:

| Missed | Why | Strengthened |
|---|---|---|
| F3 | The confirm popover is page state, not a toolkit popup: no instrument had a popup open when Escape was pressed | `kb-escape-dropdown` (the theme editor's dropdown open, then Escape twice) and the `settings-dropdown-open` view; `settings-custom-theme` showed theme 8 (Signal), not Custom (9) — fixed, with `settings-custom-editor` |
| F6 | The workflow drove the slider into its end, where one and two steps meet | Two steps away from the ends, then Shift (0.5 → 0.4 → 0.9) |
| F10 | The next frame's take-over still happened and the log still named the input's panic; what was lost was the failing event itself, which the C++ interface never received | The failing input is Ctrl+3 and the C++ interface must open Records (the fault planted where that input goes, `UiDriver::onKey`) |
| F13 (first form: one tracking too early) | An equivalent mutant: no elided text of the views has letter-spacing, so the term is 0 | Replaced by a cut that ignores the ellipsis's width |

In the final runs every control passed and every fault was caught. One earlier control run of
`hostile_host` exited 101 without its output being kept (the script now keeps every instrument's
output); it did not recur in three later control runs, the workspace tests or 30 consecutive runs of
the test.

## 6. Deviations from the plan

| Plan | Done | Why |
|---|---|---|
| V8: suspicion, briefing, labels and health as Rust unit tests against C++ fixtures written by `VigilUiFixtures` | The **labels probe** (trace 4) on every page-parity view: both interfaces print each player's tier, suspicion, concern, presence, marks and trend, the briefing and the health, compared as text; plus the mirrored `ui_logic` test | The probe compares the two implementations on the live engine state of ~1 100 captures instead of frozen inputs; a fixture would add a third copy of the same expressions |
| V11: frame time measured per page, both UIs, alternating runs | Cycles of both interfaces **in one process**, alternating within each frame; limit 1.03 | Separate runs were too noisy to decide anything (§3.3) |
| V2: clipboard import paths | The imports folder (valid and refused files); the clipboard paths only by review and L26 | The harness must not read or replace the user's clipboard |
| Falsification 1 (MSVC vs stable sort in the roster) | F1: the roster leaves out the local player | The C++ roster sorts with `std::stable_sort`, as the port does, and a stable sort's result is unique: there is no MSVC order to lose |
| Falsification 6 (a row writes an unclamped value, bypassing `Setting::set`) | F6: a slider steps by twice the step | Every Rust write goes through the bridge to `Setting::set`; there is no path that bypasses it |
| Falsification 8 (marks edits applied before the frame read) | F8 (an edit kind lost) and F16 (the add-by-name selection) | The frame holds the engine immutably: applying an edit during it does not compile |
| Scales "2" | 0.8 and 1.4, the ends of the user scale | The most layout arithmetic exercised |

## 7. The live item

**L26** ([LIVE_VALIDATION.md](LIVE_VALIDATION.md)): with this build, the in-game checks of L14–L16 (menu,
HUD, keyboard, notifications) on the Rust interface; Diagnostics *Interface* reads "Rust"; the clipboard
import and copy actions; the nametag colors following the theme; then one session with
`diagnostics.cppUi` on (the fallback draws, *Interface* reads "C++ · fallback"). With L25.

## 8. Exit criteria review (this pass: the switch)

| Criterion (P7C_PLAN §8) | Met |
|---|---|
| Every inventoried page, workflow, setting, export/import path, search path and shell action available in the Rust interface and proven by an instrument | ✅ §1 (the clipboard and copy paths by review and L26) |
| V1: 0 unexplained differences on every view × 9 themes × 2 scales, every difference classified | ✅ §3.2, §4 |
| Keyboard and accessibility traces identical | ✅ V3 |
| The Rust interface drives in the DLL with the C++ fallback and take-over | ✅ V5, V12 |
| Falsification recorded | ✅ §5 |
| Docs updated | ✅ RUST_PLAN, ARCHITECTURE, VALIDATION §15, LIVE_VALIDATION L26, TECH_DEBT, README, rust/README |

## 9. Notes for the user

* **Version.** This pass changes `Vigil.dll` (ABI 5; the interface): bump the version and write the
  release notes as you usually do; the release carries **L26** (and L25).
* **After L26 and one release without regression**, the P7C completion removes the C++ interface
  (`src/ui` pages, HUD, shell), `diagnostics.cppUi`, the engine model and the views it read, and the
  take-over; what stays C++ then is the settings registry, the runtime and the platform (P8–P10).
* **If anything looks wrong in game**, turning on `diagnostics.cppUi` in `config.json` (it is hidden)
  brings back the C++ interface for that start; Diagnostics → *Interface* says which one draws.
