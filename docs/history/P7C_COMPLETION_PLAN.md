# P7C completion — plan

The completion step of subphase P7C of [RUST_PLAN.md](RUST_PLAN.md) §7. Written before any code of this
pass, after a re-audit of the repository, [RUST_PLAN.md](RUST_PLAN.md), [P7C_PLAN.md](P7C_PLAN.md),
[docs/history/RUST_P7C_REPORT.md](RUST_P7C_REPORT.md), [ARCHITECTURE](../ARCHITECTURE.md),
[VALIDATION](../VALIDATION.md), [TECH_DEBT](../TECH_DEBT.md) and
[LIVE_VALIDATION](../LIVE_VALIDATION.md), and of the findings of the post-P7C review (§1.4).
**P8, P9 and P10 are not part of this pass.**

> **Later (P7D).** P7C-1 was done and its live item L27 passed. The two remaining steps named here,
> **P7C-2** and **P7C-3**, became the final subphase **P7D** — the P7D switch (P7C-2) and the P7D
> completion (P7C-3), with live item **L28** (not L27, which was P7C-1's): [P7D_PLAN.md](P7D_PLAN.md),
> [docs/history/RUST_P7D_REPORT.md](RUST_P7D_REPORT.md). The text below is kept as written.

| | |
|---|---|
| **Scope as the roadmap states it (RUST_PLAN §7, P7C_PLAN §7.2)** | "Then the C++ UI, the engine model and the views are removed": the C++ interface (pages, HUD, shell, toolkit, `RecordsService`), the engine model's state, the views, the fallback mode and `diagnostics.cppUi`; what the runtime takes from `src/ui` moved; the gallery and page-parity instruments frozen |
| **Gate** | Met: the P7C switch shipped (1.0-dev.25, released again as 1.0-dev.28), **L26 completed successfully** on it and the switch phase is accepted (the user's report, this pass's instruction) |
| **What the audit found** | That scope is **not one step**. The C++ interface can go now. The C++ *toolkit* cannot: the launcher (`Vigil.exe`, P8) draws with it. The engine model and the views cannot: the runtime (P9's code) reads the view in 37 places and four tools and five C++ suites read the model (§1.3). Removing them needs a runtime data boundary that does not exist yet — a switch of its own, which by RUST_PLAN §11.4 cannot ship in the release that removes what it replaces (§2) |
| **This pass** | **P7C-1, the interface removal** — the first substep of a P7C completion split in three (§2): every C++ interface file goes; the runtime keeps only what it needs from it, moved into the runtime; the C++ interface's outputs are frozen as references first; the Rust interface's failure handling without a fallback is defined and implemented; the roadmap is corrected |
| **Nature** | Removal, behavior-preserving. Every file format unchanged. The C ABI gains one function (**ABI 6**, §3.4). The engine, the services and their instruments are untouched. No threshold changes |
| **Baseline** | `e4712df` (origin/master, 1.0-dev.28, the released switch with L26 green), built in the scratchpad with the CI configuration (`/W4 /WX`, DLL, launcher, preview, `-DVIGIL_BUILD_RUST=ON`), one configure. Its `Vigil.dll` is the reference for V8; its `VigilPreview` (with the freeze additions of §4.1 only) produces the frozen references |

---

## 1. Audit

### 1.1 What the C++ interface still is

`src/ui` holds 35 files, ≈ 10 500 lines. After the P7C switch they fall in three groups:

| Group | Files | Who uses it now |
|---|---|---|
| **The interface** | `app.{h,cpp}`, `hud.{h,cpp}`, `onboarding.cpp`, `pages.h`, `page_checks.cpp`, `page_common.cpp`, `page_evidence.cpp`, `page_overview.cpp`, `page_players.cpp`, `page_records.cpp`, `page_settings.cpp`, `page_status.cpp`, `page_utilities.cpp`, `records.{h,cpp}`, `search.cpp`, `suspicion.{h,cpp}` (21 files, ≈ 7 100 lines) | The hidden fallback and take-over partner (`shadow::UiDriver`); `VigilPreview --ui cpp|compare`; the runtime (settings registration in `App::initialize`, `ui::Host` and its structs, `suspicion` for chat, `theme()` for nametags — §1.2) |
| **Interface-only toolkit** | `widgets.{h,cpp}`, `sound.{h,cpp}` (4 files, ≈ 1 390 lines) | The interface; the C++ gallery (`tools/preview/gallery.cpp`, every scene goes through `Ui`); `ui_logic_tests`; `VigilUiFixtures` (sounds); the runtime (`keyName`) |
| **The launcher's toolkit** | `gfx.{h,cpp}`, `font.{h,cpp}`, `icons.{h,cpp}`, `theme.{h,cpp}`, `anim.h`, `motion.h`, `resources.h` (11 files, ≈ 2 100 lines) | **`Vigil.exe`** (`src/platform/launcher.cpp`: `Renderer`, `Fonts`, `drawIcon`, `drawLogo`, `setTheme`/`theme`, `ease`, `motion::progress`); `VigilUiFixtures` (themes, motion, CRT); the preview's GL helpers; `resources.h` also names the DLL's font resources for the Rust interface |

### 1.2 What outside `src/ui` depends on the interface

| Dependency | Where | Resolution in this pass |
|---|---|---|
| `ui::App` registers the interface's, the sounds', the utilities' and the identity tools' settings (`App::initialize` → `registerSettings`, `registerSoundSettings`, `utilities::registerSettings`, `identity::registerSettings`) | `runtime.cpp`, `preview.cpp` | **Moved verbatim** to `src/shadow/ui_settings.{h,cpp}` (`registerInterfaceSettings()`), called at the same point (same keys, labels, tooltips, ranges, choices, defaults, groups, warnings, **order**). The theme and accent names are written out there (they are declarations; the frozen declaration reference, V4, proves them unchanged) |
| `ui::Host`, `RuntimeStatus`, `EngineInfo`, `ServicesInfo`, `InterfaceInfo`, `TraceInfo`, `FaceTexture`, `SignalStatus`, `Cursor` | `runtime.*`, `rust_ui.*`, `ui_driver.*`, `preview.cpp` | **Moved** to `src/shadow/ui_host.h` — the contract between the Rust interface's bridge and its host (namespace `vigil::ui` kept: no caller changes but the include) |
| `ui::buildBriefing`, `tierOf`, `tierGlyph`, `kGlyph*`, `marksOf` — the match briefing in chat, the chat alert glyph | `runtime.cpp` | **Moved verbatim** (the non-drawing half of `suspicion.cpp`) to `src/game/chat_language.{h,cpp}`; it reads the view until P7C-2 |
| `ui::keyName` — the activation chat line, the hotkey notice | `runtime.cpp` | **Moved verbatim** to `chat_language` |
| `ui::theme()` — nametag outline, marker ring and verdict colors | `runtime.cpp` `onRenderEntities` | **The Rust theme**: ABI 6 `vigil_rs_theme_highlight` returns the active theme's severity color for a confidence and its verdict color, packed as the runtime packed them (§3.4). The Rust interface completes a theme crossfade in idle frames, as the C++ App's `follow()` did for the nametags during the switch release |
| `ui::App::setEngine` after an engine restart (`followEngine`) | `runtime.cpp`, `preview.cpp` | Removed: the Rust interface follows the engine by the generation it is given every frame (P7C) |
| `diagnostics.cppUi` | `runtime.cpp` | No longer registered; a `config.json` that holds it keeps it (unknown keys are written back) and it does nothing — as with the P5 and P7A switches |
| `launcher.cpp` includes `widgets.h` | `src/platform` | The include goes (nothing of it is used); the launcher keeps the 11 toolkit files |

### 1.3 What depends on the engine model and the views

The view (`src/shadow/view.*`) is a C++ `detection::Engine` that never computes, updated after every Rust
engine call and checked by digests; the *engine model* is the state and declaration half of
`src/detection` it is made of. After this pass nothing in the interface reads them. These still do:

| Reader | What it reads | Consequence |
|---|---|---|
| `src/game/runtime.cpp` (37 sites) | `alerts()`/`alertSeq()` (chat alerts), `marks()` (confirmed/watched/exempt: chat glyphs, highlights), `session().players()` (highlights, `/vigil <player>`, the world-hook trigger), `match()` and `lastTimeMs()` (the chat briefing), `checks()` (alert check names), `schema()` (engine settings registration), `SettingsSync` (configuration pushed through the view) | Needs a **runtime query boundary** to the Rust engine (alerts since a sequence, marks flags, the players a highlight needs, the briefing inputs, the declaration) — new ABI functions and a new read path for live-only features (chat alerts, briefing, highlights) |
| `src/shadow/host.*`, `digest.*`, `dump.*` | The view, its digests and the full-state dump | Simplify when the view goes |
| `tools/parity`, `tools/formats`, `tools/shadow`, `tools/replay` | The model through the host (`VigilParity`'s full-state dump, the format fixtures' generators, the offline host harness) | Rust-native twins exist for most (`vigil-parity`, `vigil-fmt`); the rest are frozen or retired |
| `tests/detection_tests`, `records_tests`, `validation_tests`, `shadow_tests`, `engine_world.h` | The model (C++ engine suites driving the Rust engine through the host) | Retired against their recorded counts (their Rust twins exist: `test_parity`); `shadow_tests` rewritten with the host |

**Finding A1 — the model and the views cannot be removed in this pass.** It is not a matter of effort:
the runtime's chat alerts, briefing and highlights would change their data source, a behavior switch of
live-only features. RUST_PLAN §11.4 forbids removing what a switch replaces in the release that
switches; the project's pattern (P5, P7A, P7C) is a switch with a fallback, a live item, then the
removal. → §2.

**Finding A2 — the C++ toolkit cannot be removed in this pass.** `Vigil.exe` draws its window with
it, and porting the launcher is P8. → the launcher's 11 toolkit files stay until P8; the
interface-only toolkit (`widgets`, `sound`) goes now.

### 1.4 The post-P7C review findings, and how this pass answers each

| Finding | Answer |
|---|---|
| The launcher still depends on parts of the C++ toolkit | A2: the launcher's toolkit stays until P8 and is linked into `Vigil.exe` (and test tools) only — **no C++ interface or toolkit code remains in `Vigil.dll`** (V8). Roadmap: the toolkit's removal moves to P8 (§7) |
| The runtime still depends on parts of the C++ view/model layer | A1: §2 splits the completion; this pass moves the runtime off every **interface** file (§1.2); its reads of the view are P7C-2 |
| Several tools and tests still depend on the view/model layer | §1.3 lists them; they go with the model in P7C-3 |
| P7C completion may require changes to the roadmap assumptions | §7: four corrections |
| Post-completion UI failure handling is not yet formally defined | §3.3 defines it (restart once, then stop; never a game without detection) and V5 proves it |
| UI references should be frozen before deleting the final C++ implementation | §4: every instrument that compared against the C++ interface (pixels, probes, workflows, gallery, test counts, settings declarations) is frozen from the baseline first, with the freeze itself verified (C++ = Rust at freeze time; two Rust runs identical) |
| CI validation gaps | §5: the gaps, what this pass closes (the frozen references in CI's UI job, scale 1.0, the thread check, the ABI string, retired-suite accounting) and what stays open with its reason |

Also re-checked: P7C_PLAN §2.7's client-thread assertion was not implemented (now in the driver, §3.3);
`page_parity` captured scales 0.8 and 1.4 only (1.0 added, §4.2); the UI instruments are skipped (77) on
hosted runners (§5).

## 2. The completion split

| Substep | Scope | Why separate | Exit |
|---|---|---|---|
| **P7C-1 — interface removal** (this pass) | The C++ interface and the interface-only toolkit removed (§3.1); the runtime off `src/ui` but the launcher toolkit (§1.2); the fallback, take-over and `diagnostics.cppUi` removed; post-completion failure handling (§3.3); the C++ interface's outputs frozen (§4); ABI 6 | The only part whose replacement (the Rust interface) already shipped, drove a release and passed its live item (L26) | §6 |
| **P7C-2 — runtime data boundary** (a switch) | The runtime, the preview and the tools read the **Rust engine** through query functions (alerts, marks, highlight players, briefing inputs, declaration, configuration); the view stays, checked, as the hidden fallback read path for one release; a live item (L27: chat alerts, briefing, highlights, `/vigil <player>`) | A change of data source for live-only features: needs its own release and live item before anything is removed (RUST_PLAN §11.4) | Offline: every runtime query equal to the view's answer after every call over the golden trace, the corpus and the generated sessions; live: L27 |
| **P7C-3 — model and view removal** | The view, the view digests and their checks, the engine model in `src/detection` (the state and declaration types; marks/snapshot/trace/replay/config only as far as nothing reads them), the C++ engine-level suites (retired against their records), the model-reading tools (frozen or replaced by their Rust twins); the C++ settings registry stays (P9) | Removal one release after P7C-2 | Every instrument green against the frozen references; **P7 complete** |

**P7 is not complete at the end of this pass** (outcome B of the instruction). §8 says what remains.

## 3. Design

### 3.1 Removed, kept, added

| | Files |
|---|---|
| **Removed** (27) | `src/ui/`: `app.cpp`, `app.h`, `hud.cpp`, `hud.h`, `onboarding.cpp`, `pages.h`, `page_checks.cpp`, `page_common.cpp`, `page_evidence.cpp`, `page_overview.cpp`, `page_players.cpp`, `page_records.cpp`, `page_settings.cpp`, `page_status.cpp`, `page_utilities.cpp`, `records.cpp`, `records.h`, `search.cpp`, `suspicion.cpp`, `suspicion.h`, `widgets.cpp`, `widgets.h`, `sound.cpp`, `sound.h`; `tools/preview/gallery.{h,cpp}` (the C++ gallery: frozen, §4.3); `tests/ui_logic_tests.cpp` (retired against its record, §4.5); `tools/ci/ui_cost.py` (no C++ to compare with; its last table is in the report) |
| **Kept until P8** (11) | `src/ui/`: `gfx.{h,cpp}`, `font.{h,cpp}`, `icons.{h,cpp}`, `theme.{h,cpp}`, `anim.h`, `motion.h`, `resources.h` — library `vigil_toolkit` (was `vigil_ui`), linked by `Vigil.exe`, `VigilUiFixtures` and `VigilPreview` (GL helpers), **not by `Vigil.dll`** |
| **Added** | `src/shadow/ui_host.h`, `src/shadow/ui_settings.{h,cpp}`, `src/game/chat_language.{h,cpp}` (moved code, §1.2); `tests/fixtures/ui-reference/` (§4); `vigil_rs_theme_highlight` (ABI 6); P7C_COMPLETION_PLAN.md, docs/history/RUST_P7C_COMPLETION_REPORT.md |
| **Changed** | `CMakeLists.txt`; `runtime.{h,cpp}`; `ui_driver.{h,cpp}`, `rust_ui.{h,cpp}`, `vigil_rs.h`; `launcher.cpp` (one include); `tools/preview/preview.cpp` (Rust interface only); `tools/ui_fixtures/ui_fixtures.cpp` (no sounds: frozen); `tools/ci/page_parity.py`, `ui_workflows.py`, `ui_switch.py`, `toolkit_parity.py` (frozen references), `test_parity.py` + `tests/test-parity.json` (a retired suite); `.github/workflows/validate.yml`; `vigil-ffi` (ABI 6 and its tests), `vigil-app` (`app.rs`: the idle crossfade) |

### 3.2 Modes after the completion

There is one interface. `shadow::UiDriver` keeps the App-shaped interface the runtime and the preview call
(lifecycle, deep links, input, cursor, text input, render, notify, activation) and owns the Rust interface,
its failure handling and its status.

### 3.3 Post-completion failure handling (defined)

The C++ fallback is gone, so a Rust interface failure can no longer hand the frame to another interface.
The rule follows the engine's (P5 completion) and the services' (P7A completion): **restart once per
game start, then stop; the game and detection never depend on the interface.**

| State | When | What the user has |
|---|---|---|
| **Running** | The Rust interface started and works | Menu, HUD, notifications, briefing card |
| **Restarted** | A caught panic or refusal in any interface call (frame, input, command, state, probe). The failed frame's GL state was restored by the frame guard (P7C V5). The driver frees the handle and creates a fresh interface at once (settings, records folder, version read again from the host); if the menu was open it is opened again (on Overview — the navigation state was the failed interface's, as D3 of the switch); the failing input is **not** replayed to the fresh interface (it could fail it again). At most **1** restart per game start | Everything; the menu reopens on Overview; Diagnostics *Interface* "Rust · restarted" with the reason; `runtime.log` names it |
| **Stopped** | A failure of the restarted interface, or the restart cannot create one | **No interface for the rest of this game start**: the menu cannot open (a menu that was open is closed and its host screen released), no HUD, no notifications or briefing card. The runtime says so in chat once when it stops and again on every open request (menu key, `/vigil`). **Detection, the user's files, chat alerts, the chat briefing, sounds of chat alerts and the world highlight continue**; the nametag colors keep the last theme |
| **Unavailable** | The interface could not be created at start (the library check refused it) | As Stopped, from the start |

Other failures, unchanged: a panic while the interface's marks edits are applied poisons the **engine**,
not the interface — the engine host restarts the engine (P5 rules) and the interface keeps drawing. The
theme query (`vigil_rs_theme_highlight`) takes no handle and catches panics; if it ever fails the runtime
draws the highlight in a neutral color and logs once.

**Thread rule.** Every driver call is on the client thread (P7C_PLAN B4). The driver records the thread at
`start` and, on a call from another thread, logs once and counts it (Diagnostics); it does not refuse the
call (refusing could leave the menu stuck on a host with an unexpected threading model). This implements
P7C_PLAN §2.7's assertion safely in a release build.

### 3.4 ABI 6

| Addition | Purpose |
|---|---|
| `int32_t vigil_rs_theme_highlight(float confidence, uint32_t* severity_rgb, uint32_t* verdict_rgb)` | The active theme's (`vigil_ui::theme::theme()`) severity color for a confidence and its verdict color, each packed `(int)(r*255+0.5) << 16 | …` exactly as `Runtime::onRenderEntities` packed the C++ theme's. No handle (the theme is the toolkit's global state; it outlives a stopped interface); panics caught; null outputs refused |

Every ABI 5 function and struct unchanged; `VIGIL_RS_ABI_VERSION` 6, `BUILD_INFO` "C ABI 6"; the layout
digest unchanged in content (no struct changed) but recomputed with the version.

## 4. Frozen references (before anything is removed)

Every instrument that compared the Rust interface with the C++ one is frozen from the baseline, in
`tests/fixtures/ui-reference/`, **before** a C++ interface file is deleted. Each freeze is itself checked:
the C++ and the Rust side equal at freeze time (the switch's proof, re-run), and the Rust side
reproducing itself in a second run (no clock or thread noise in what is frozen).

### 4.1 Harness changes made first (on the baseline)

1. `VigilPreview --fixed-clock` also fixes the wall clock the labels read: it is the time the scratch
   marks were written plus 90 s and the frame time, for both interfaces — not the wall clock at capture
   start (the age labels "1m ago" no longer depend on how long the warm-up took).
2. Each capture prints a 64-bit FNV-1a digest of its RGBA frame (`digest cpp|rust|ui <hex>`) and the GL
   renderer (`renderer <vendor> | <renderer> | <version>`).
3. `--declarations <file>` writes every registered setting's declaration (key, label, tooltip, warning,
   group, type, range, choices, default, advanced, deferred) in registry order.

### 4.2 What is frozen

| Reference | Content | Renderer-bound? | Checked by (after the removal) |
|---|---|---|---|
| `pages/` | Per capture (62 views × 9 themes × scales 0.8 and 1.4, **plus every view at scale 1.0 in theme 0**, 17 key sequences × 2 scales, 2 search-corpus runs): the frame digest and every probe (state, focus order and focused control, labels, search results) | Digests: yes (the frozen renderer is recorded); probes: no | `page_parity.py` (`--ui rust`): probes always; pixels when the renderer matches, otherwise reported as not comparable (and `--require-pixels` fails) |
| `workflows/` | Per workflow (13 and the untouched state): the masked `marks.json`, settings, records folders, host actions and the navigation state | No | `ui_workflows.py` |
| `gallery/` | The C++ gallery's raw-RGBA digest per scene × 9 themes × scales 1 and 1.5 | Yes | `toolkit_parity.py` (the Rust gallery against it) |
| `settings-declarations.txt` | Every declaration the preview registers (engine, interface, sounds, utilities, identity), in order | No | `VigilPreview --declarations` compared by `ui_workflows.py` |
| `tests/test-parity.json` | The 5 `ui_logic` tests' last C++ run (expectations, frames) — the suite **retired** | No | `test_parity.py` (the Rust twins must still match the record) |
| `tests/fixtures/ui/sounds.txt` | Already committed; no longer regenerated (no C++ sound synthesis) | No | The Rust `vigil-ui` fixtures test |

**Renderer re-anchoring.** A pixel digest is only comparable on the renderer it was frozen on (driver and
GPU rasterize the same calls differently). On another renderer the probes still hold; to re-anchor the
pixels, the last build that matched the frozen digests renders the same captures there and those become
the new digests (that build was proven equal to the C++ interface; the anchor stays transitive).
Recorded in VALIDATION §15.

### 4.3 The gallery

The C++ gallery interprets every scene through the C++ `Ui` (widgets): it cannot outlive `widgets.cpp`.
Its outputs are frozen (4.2); the scenes stay and keep driving the Rust gallery (`vigil-preview
--gallery`). The launcher's toolkit (kept until P8) is thereby anchored too: its primitives are what the
gallery scenes draw.

### 4.4 The UI fixtures

`VigilUiFixtures check` keeps regenerating and checking `crt.txt`, `themes.txt`, `motion.txt` from the
C++ toolkit that stays (they guard the launcher's toolkit against the Rust one until P8); `sounds.txt` is
frozen (its generator is gone with `sound.cpp`), still read by the Rust tests.

### 4.5 The `ui_logic` suite

`ui_logic_tests` tested the interface (suspicion language, labels, number entry, focus order, sounds).
Its five tests have Rust twins of the same names in `vigil-app` (P7C). The suite is retired like the
three engine tests of P5: its last C++ run (`--counts`, the baseline) is recorded in `test-parity.json`,
`test_parity.py` accepts a suite whose C++ side is retired, and the twins must still match the record.

## 5. CI

| Gap (review) | This pass |
|---|---|
| The UI instruments compared C++ with Rust; after the removal there is no C++ side | They compare with the frozen references; CI's UI job runs them (informational on hosted runners, which skip without FBOs) and the required build job runs `ctest` (the same, skipping 77) |
| Hosted runners have no framebuffer objects: every UI instrument is skipped (77) in CI | **Open**, recorded: the probes could run on GDI's software OpenGL 1.1 if the Rust interface rendered without FBOs; that needs a no-FBO path in the Rust renderer (blur, captures) and is listed for P7C-2 (TECH_DEBT). Locally (and on any machine with a GPU) every instrument runs |
| Scale 1.0 was never captured | Every view at 1.0 (theme 0) added to the page reference |
| The client-thread rule was not checked | The driver's thread check (§3.3) |
| "C ABI 5" | "C ABI 6"; the UI smoke job renders the Rust interface only |
| `test_parity` could not account for a removed C++ suite | Retired suites (§4.5) |
| UI cost compared in one process with C++ | Retired (nothing to compare); the last table is in the report; the Diagnostics *Interface* row keeps the live frame time |

## 6. Validation (this pass)

| # | Requirement | Instrument |
|---|---|---|
| V1 | **Pages** — the Rust interface, alone, draws what the frozen C++ interface drew on every view, key sequence and query | `page_parity.py` against `pages/`: every probe equal; every frame digest equal on the frozen renderer; 0 view repairs |
| V2 | **Workflows** — the mutating paths leave what the C++ interface left | `ui_workflows.py` against `workflows/`; each workflow still changes what it must |
| V3 | **Gallery** — the Rust toolkit still draws the C++ toolkit's pixels | `toolkit_parity.py` against `gallery/` |
| V4 | **Settings declarations unchanged** by the move of the registration | `VigilPreview --declarations` = `settings-declarations.txt`, byte for byte (order included) |
| V5 | **Failure handling** (§3.3) | `ui_switch.py`: default (Running); a panic in a frame, an input and a command → a fresh interface draws the next frame, the open menu is open again, the GL state after the failed frame equals the state before it, Diagnostics "Rust · restarted", the log says why; a second failure → Stopped (nothing drawn, the menu closed and acknowledged, open requests refused with the notice, GL unchanged); a creation failure → Unavailable; the marks failure → the engine restarts and the interface keeps drawing; B1 (alerts taken after an engine restart) |
| V6 | **Nametag colors** — `vigil_rs_theme_highlight` gives the colors the runtime computed from the C++ theme | A fixture written by `VigilUiFixtures` from the C++ theme (which stays until P8): every theme incl. Custom × every accent × both contrasts × confidences 0…100 by 0.25 and the edges → `vigil-ffi` test against the function, bit for bit |
| V7 | **The moved runtime code is the code that ran** | `chat_language.cpp` and `ui_settings.cpp` are moved text (the diff shows only includes, namespaces and the theme/accent name lists written out); V4 for the registration; the chat language's twin (`vigil-app::suspicion`) is guarded by the labels probe of V1 |
| V8 | **Binary** | `Vigil.dll`: "C ABI 6", none of the toolkit's or interface's object files in its link (the link command), size and imports against the baseline with every change classified, static TLS and no TLS callback, each font once; `Vigil.exe` still links the toolkit and `--self-check` passes |
| V9 | **Nothing else changes** | `engine_parity`, `services_mode`, `services_parity`, `test_parity` (with `ui_logic` retired), `format_round_trips`, `ui_fixtures`, the suites, `VigilParity` digest `BD8432B1…`, golden replay |
| V10 | **Gates** | Full CTest on a fresh copy; `/W4 /WX` with 0 warnings; `cargo fmt --check`, `clippy --all-targets -D warnings`, `cargo test`; `unsafe` only in `vigil-ui::sys` and `vigil-ffi::abi`; `--self-check`; `validate_repo` |
| V11 | **Falsification** | ≥ 10 faults (§6.1), each caught by the instrument named, after a control run |

### 6.1 Falsification

1. An Overview label changed in the Rust interface → V1 (pixels and the labels probe).
2. The top bar registers Close before the search field (Tab order) → V1 keyboard probes.
3. Search ranks settings above an exact player name → V1 search probes.
4. Confirm writes the reasons in reverse → V2 `marks.json`.
5. A slider steps by twice its step → V2 settings.
6. A moved declaration changes (a default in `ui_settings.cpp`) → V4.
7. The driver stops instead of restarting on the first failure → V5.
8. The Stopped interface still accepts an open request → V5.
9. The frame guard skips restoring the matrix stacks → V5 (GL state).
10. `vigil_rs_theme_highlight` truncates instead of rounding → V6.
11. A widget drawn one pixel off in the Rust toolkit → V3.
12. A `ui_logic` twin loses an expectation → `test_parity` (the retired record).
13. The restarted interface replays the failing input → V5 (it would fail again and stop).

## 7. Roadmap corrections (RUST_PLAN §7 and P7C_PLAN §7)

1. **P7C completion is split into P7C-1, P7C-2, P7C-3** (§2). P7 completes with P7C-3.
2. **The C++ toolkit is removed in P8, not P7C**: the launcher draws with it; P8 ports the launcher onto
   `vigil-ui` and removes `src/ui` (and the preview's use of its GL helpers, `VigilUiFixtures`'s C++ side,
   which then freezes `crt`/`themes`/`motion`).
3. **The runtime's reads of the engine move in P7, not P9**: P9 ports the adapter (JNI) and was assumed
   to inherit a runtime that reads the view; after P7C-2 it reads the Rust engine through queries, so P9
   ports the runtime's logic onto Rust data directly.
4. **"C++ UI removed" in P7C's exit criteria** reads "the C++ interface removed (P7C-1); the engine model
   and the views removed (P7C-3); the launcher's toolkit with P8".

## 8. Work plan

1. Baseline build and gate (CTest at the end with the final gate's comparison).
2. Harness changes (§4.1) on the baseline; freeze (§4.2) with the freeze checks; record `ui_logic`'s
   counts.
3. Remove (§3.1); move the runtime's pieces (§1.2); `vigil_toolkit`; the driver's failure handling and
   thread check; ABI 6; the preview on the Rust interface only.
4. Instruments in reference mode; `test_parity` retired suites; CI.
5. V1–V10; falsification (V11); the final gate on a fresh copy.
6. Documents (§9).

## 9. Documentation

| Document | Change |
|---|---|
| `docs/history/RUST_P7C_COMPLETION_REPORT.md` | New: what was removed, what remains and why, results, falsification, deviations, whether P7 is complete, **Readiness for P8** |
| RUST_PLAN | Status; §6.2 (status after P7C-1), §6.3 (the interface's failure handling); §7 (P7C split, P7C-1 ✅, P7C-2/3 pending; P8 owns the toolkit; P9 note); §8 (verified at P7C-1); §10.12 |
| P7C_PLAN | §7 points to this plan (its completion assumption corrected) |
| ARCHITECTURE | Layers (no C++ interface; `vigil_toolkit` = the launcher's), data flow (the driver, the theme query), threads, modules, boundaries |
| VALIDATION | Suites (`ui_logic` retired), §14 (gallery frozen), §15 (frozen references, re-anchoring, failure handling); CI |
| LIVE_VALIDATION | L26 recorded as passed (the user's report); new **L27** (the completion's release: the Rust interface alone, restart/stop never seen in normal play, nametag colors, `diagnostics.cppUi` does nothing); checklist; §6.7 |
| TECH_DEBT | P7C completion section: the view/model kept until P7C-3, the launcher toolkit until P8, the moved chat language reading the view, the no-FBO CI gap, the renderer-bound pixel reference; the P7C-switch items resolved |
| README, rust/README | Layout (no C++ interface), modes, instruments |

## 10. As implemented (deviations from this plan)

Recorded after the implementation; the report (docs/RUST_P7C_COMPLETION_REPORT.md §8) gives the
reasons in full.

| Plan | As implemented | Why |
|---|---|---|
| §3.1: "Removed (27)" | **28** — the list in §3.1 names 28 files (24 in `src/ui`, the gallery's 2, `ui_logic_tests.cpp`, `ui_cost.py`); the count was wrong, the list complete | A miscount |
| §4.1: `--fixed-clock` fixes the labels' clock | `--reference` (implies `--fixed-clock`): the detection epoch is overridden for the scratch marks and the saved profile (`detection::setEpochOverrideMs`, tools only), the world band is cleared every frame (as compare mode did), the interface reads a fixed version and build ("1.0-reference"), the runtime log tail's times read `00:00:00`, and the tick cost is shown as 0 (interface command 16) | A determinism sweep (every view twice) found five run-to-run sources the plan did not list: the band, the version, the log tail, the measured tick cost and the dates of the records. With them fixed, 80 of 80 sweeps reproduce. Captures that show the version or the tick cost are listed in `pages.json`'s `version_views`: their frozen digest is the reference-mode frame, proven equal to the C++ interface's by the probes (with the version substituted) and by every other view |
| §4.2: directories `pages/`, `workflows/`, `gallery/` | Files `pages.json`, `workflows.json`, `gallery.json` (digests per renderer, probes deduplicated by hash) | Smaller, one file per instrument |
| §4.2: `workflows/` holds the records folders | Each records file is kept as its masked name and the SHA-1 of its masked text; the version that wrote a profile (`"vigil": …`) is masked like the save times | The first freeze kept whole profiles and exports: 13.1 MB (now 160 KB). Unmasked, the version would have failed the check at the next version bump |
| §4.2: declarations compared by `ui_workflows.py` | A CTest of its own, `ui_declarations` (`tools/ci/ui_declarations.py`); it needs no OpenGL, so it **runs on hosted runners** (the one interface reference CI always checks) | Clarity; it closes part of the §5 gap |
| §3.3: thread recorded at `start` | Recorded at the **first call after** `start` | `Runtime::initialize` (which starts the driver) runs on the injection worker thread; every later call is on the client thread |
| §3.3: restart keeps what the failed interface announced | Interface **command 17** (resume): the fresh interface takes the engine's alert sequence and match count as already announced (no re-announced alerts or briefing) | Without it a fresh interface would announce every alert in the engine's list again |
| §3.2/§1.2: the theme crossfade completes in idle frames | `vigil-app` applies the settings in idle frames too (menu closed, HUD idle), so a theme changed in `config.json` reaches the highlight colors | The C++ App's `follow()` did this during the switch release |
| §6 V6: every accent × both contrasts in the fixture | The fixture (`tests/fixtures/ui/highlight.txt`, from the C++ theme) covers the 9 built-in themes and 4 Custom themes × 209 confidences (−2…102 by 0.5, with off-grid values); a Rust test proves the highlight colors independent of the accent and of higher contrast (they change only the accent, the first chart color, secondary text and borders, in both implementations) | Fixture size; the independence is structural |
| §6 V5: Stopped "open requests refused with the notice" | The preview proves Stopped (nothing drawn, the menu closed, GL unchanged); the chat notice is the runtime's (`Runtime::handleMenu`) and is live-checked (L27) | The preview does not run the runtime |
| §1.2: `launcher.cpp` includes `widgets.h`, "nothing of it is used"; `keyName` moves to `chat_language` | The launcher **does** use `keyName` (its "press Right Shift in game" line reads the menu key from `config.json`): `keyName` moved verbatim to `src/core/key_names.{h,cpp}` (`vigil_core`, shared by the launcher and the runtime) | The audit missed the launcher's call; the first build found it |
| §3.1: the toolkit's 11 files stay as they are | A 12th: `src/ui/anim.cpp` holds the global motion level (`motionLevel`, `setMotionLevel`, declared in `anim.h`), moved verbatim from `widgets.cpp`: the launcher's `motion::progress` and the UI fixtures read it | Defined in `widgets.cpp` until then; the first link found it |
| — | `VigilPreview` gains `--unavailable` (the driver's next start refused) and `--fail-at F[,F…]:P` (several failures) for V5 | The Unavailable and Stopped states |
| — | `vigil-preview` prints the renderer line too | The gallery reference is renderer-bound |
