# Rust migration — P7C completion, first substep (P7C-1): the C++ interface removed

Completion of subphase P7C of [RUST_PLAN.md](../RUST_PLAN.md) §7. Plan:
[P7C_COMPLETION_PLAN.md](../P7C_COMPLETION_PLAN.md). Before it: the P7C switch
([RUST_P7C_REPORT.md](RUST_P7C_REPORT.md)), shipped in 1.0-dev.25 (released again as 1.0-dev.28),
with its live item **L26 completed successfully** and the switch phase accepted.
**P8, P9 and P10 were not started.**

> **Later (P7D).** L27 passed with no regressions. **P7C-2** and **P7C-3** below became the final
> subphase **P7D** (the P7D switch and the P7D completion; live item **L28**):
> [P7D_PLAN.md](../P7D_PLAN.md), [RUST_P7D_REPORT.md](RUST_P7D_REPORT.md). The text below is kept as
> written.

| | |
|---|---|
| Outcome | **B — P7 is not fully complete.** The completion as the roadmap stated it ("the C++ UI, the engine model and the views are removed") is three steps, not one (§2). This pass did the first, **P7C-1**, in full: every C++ interface file is gone, and so are the fallback, the take-over and `diagnostics.cppUi`. The runtime no longer reads any interface file. The interface's failure handling without a fallback is defined and proven, and every C++ interface output was frozen before the removal. **P7C-2** (the runtime reads the Rust engine instead of the view: a switch, with a live item) and **P7C-3** (the engine model and the views removed) remain. The C++ toolkit's drawing core stays for the launcher until **P8** |
| What changes for the user | Nothing they should notice. The Rust interface was already drawing (P7C switch); now it is the only one. Diagnostics → *Interface* reads "Rust" ("Rust · restarted" after a failure, "Stopped" after a second one). The world highlight's colors come from the Rust theme (same values, proven bit for bit). A hidden `diagnostics.cppUi` in `config.json` does nothing |
| What was removed | 28 files, 9 215 lines: the C++ interface (21 files in `src/ui`), its widgets and sounds (4), the C++ gallery (2), `ui_logic_tests.cpp` and `ui_cost.py`; `Vigil.dll` **−849 920 bytes** (6 146 560 → 5 296 640), imports unchanged |
| Evidence | §4: against the frozen references, 1 214 page captures and 4 240 probes with 0 differences; 13 workflows and the untouched state with 0 differences; 774 gallery captures with 0 differences; 283 settings declarations byte for byte; the retired `ui_logic` record. The failure handling (restart, resume, stop, unavailable) and the GL state across a failure proven. The highlight colors equal the C++ theme's on 2 717 fixture points. The final gate on a fresh copy (§4.1): 19 of 20 CTest tests passed in the gate run; `engine_parity` timed out there in an unexplained stall and passed when re-run alone. 13 of 13 faults caught (§5) |

---

## 1. What the audit found

The plan (P7C_COMPLETION_PLAN §1) re-audited the repository and the documents against the post-P7C
review. Its findings, and what this pass did with each:

| Finding | What this pass did |
|---|---|
| **The launcher depends on the C++ toolkit** (`Vigil.exe` draws its window with `Renderer`, `Fonts`, icons, the theme, motion) | The toolkit cannot go before the launcher is ported (P8). Split: the **interface-only** toolkit (`widgets`, `sound`) was removed. The **launcher's** toolkit (12 files, 2 461 lines, library `vigil_toolkit`) stays, linked by `Vigil.exe`, `VigilUiFixtures` and `VigilPreview` (GL helpers) and **not by `Vigil.dll`** (V8). The roadmap now places its removal in P8 |
| **The runtime depends on the C++ view/model** (37 sites: chat alerts, marks, highlights, `/vigil <player>`, the briefing, check names, the declaration, the configuration push) | Removing the model needs a runtime query boundary to the Rust engine. That changes the data source of live-only features, so it is a switch, and RUST_PLAN §11.4 forbids removing in the same release what a switch replaces. Split: **P7C-2** (the boundary, with a live item), then **P7C-3** (the removal). This pass moved the runtime off every **interface** file (§3.2) |
| **Tools and tests depend on the view/model** (`VigilParity`, `VigilFormats`, `VigilShadow`, `VigilReplay`, five C++ suites) | They go with the model in P7C-3 (frozen, or replaced by their Rust twins, or retired against their records) |
| **The roadmap assumptions need to change** | Four corrections (§6) |
| **UI failure handling after the completion is undefined** | Defined (§3.3) and proven (V5) |
| **The UI references must be frozen before the C++ implementation is deleted** | Done first, each freeze verified (C++ = Rust when frozen) (§3.4) |
| **CI has validation gaps** | Closed where possible, the rest recorded (§3.5) |

## 2. The split, and where this pass stands

| Substep | Scope | State |
|---|---|---|
| **P7C-1 — interface removal** | The C++ interface and the interface-only toolkit removed; the runtime off `src/ui` except the launcher toolkit; the fallback, take-over and `diagnostics.cppUi` removed; failure handling without a fallback; ABI 6; every C++ interface output frozen | ✅ **this pass** |
| **P7C-2 — runtime data boundary** (a switch) | The runtime, the preview and the tools read the Rust engine through query functions (an ABI step); the view stays one release as the checked, hidden fallback read path; offline every query equal to the view's answer after every call; live L27 | ⏳ next. Its plan is to be written then, from P7C_COMPLETION_PLAN §2 and §1.3 |
| **P7C-3 — model and view removal** | The view, its digests and checks; the engine model's state types; the model-reading tools; the C++ engine-level suites retired against their records | ⏳ one release after P7C-2. **P7 completes here** |

## 3. What was done

### 3.1 Removed, and what remains

**Removed (28 files, 9 215 lines):** in `src/ui`: `app.{h,cpp}`, `hud.{h,cpp}`, `onboarding.cpp`, `pages.h`,
`page_checks.cpp`, `page_common.cpp`, `page_evidence.cpp`, `page_overview.cpp`, `page_players.cpp`,
`page_records.cpp`, `page_settings.cpp`, `page_status.cpp`, `page_utilities.cpp`, `records.{h,cpp}`,
`search.cpp`, `suspicion.{h,cpp}`, `widgets.{h,cpp}`, `sound.{h,cpp}`; `tools/preview/gallery.{h,cpp}`;
`tests/ui_logic_tests.cpp`; `tools/ci/ui_cost.py`. Also removed: `VigilPreview --ui cpp|compare` (refused,
exit 2), the hidden fallback mode, the take-over, `diagnostics.cppUi` (no longer registered; a
`config.json` that holds it keeps it, unused), `ui::App::setEngine` after an engine restart, and the
C++ sound synthesis (`tests/fixtures/ui/sounds.txt` is frozen and still read by the Rust tests).

**What remains of the C++ UI, and why:**

| Remains | Files | Why | Goes in |
|---|---|---|---|
| The launcher's toolkit (`vigil_toolkit`) | `src/ui/`: `gfx.{h,cpp}`, `font.{h,cpp}`, `icons.{h,cpp}`, `theme.{h,cpp}`, `anim.{h,cpp}`, `motion.h`, `resources.h` (12 files, 2 461 lines) | `Vigil.exe` draws its window with it. `VigilUiFixtures` regenerates `crt`, `themes`, `motion` and `highlight` from it, which guards the Rust toolkit against it. `resources.h` names the DLL's font resources the Rust interface uses | **P8** (the launcher on `vigil-ui`) |
| The view and the engine model | `src/shadow/view.*`, `host.*`, `digest.*`, `dump.*`; the state and declaration half of `src/detection` | The runtime reads them in 37 places; four tools and five suites read the model | **P7C-3**, after **P7C-2** |
| The C++ settings registry | `src/core/settings.*` | The runtime registers into it and the interface reads it through the host bridge | **P9** (moves with the runtime) |
| The runtime's chat language | `src/game/chat_language.{h,cpp}` (moved verbatim from `suspicion.cpp`) | The chat briefing and the alert glyph. It reads the view | Its data source in **P7C-2**; its code in **P9** |

### 3.2 What the runtime took from `src/ui`, moved

| What | From | To | Proof |
|---|---|---|---|
| The interface's, sounds', utilities' and identity tools' settings declarations | `ui::App::initialize` | `src/shadow/ui_settings.{h,cpp}` (`registerInterfaceSettings()`), at the same point, in the same order | V4: 283 declarations byte for byte |
| `ui::Host` and its structs | `src/ui/app.h` | `src/shadow/ui_host.h` (namespace kept) | The build; V1, V5 |
| The match briefing and the chat alert glyph | `src/ui/suspicion.cpp` (non-drawing half) | `src/game/chat_language.{h,cpp}` | Moved text; its Rust twin is guarded by the labels probe (V1) |
| `keyName` | `src/ui/widgets.cpp` | `src/core/key_names.{h,cpp}` (`vigil_core`), shared by the launcher and the runtime | Moved text |
| The motion level | `src/ui/widgets.cpp` | `src/ui/anim.cpp` (the toolkit) | Moved text; `motion.txt` fixture |
| The highlight's colors (`ui::theme()`) | The C++ theme | **ABI 6** `vigil_rs_theme_highlight` (the active Rust theme; no handle; panics caught; a neutral color and one log line if refused) | V6: `highlight.txt` (C++ theme, 13 themes × 209 confidences) = the function, bit for bit |

### 3.3 Failure handling without a fallback (defined and implemented)

| State | When | What the user has |
|---|---|---|
| **Running** | The Rust interface started | Everything |
| **Restarted** | A caught panic or refusal in any call. The failed frame's GL state was restored by the frame guard. A fresh interface is created at once and given **command 17 (resume)**, which takes the engine's alerts and briefings as already announced, so nothing is announced twice. A menu that was open reopens on Overview. The failing input is **not** replayed. At most once per game start | Everything; Diagnostics "Rust · restarted" with the reason; `runtime.log` names it |
| **Stopped** | A second failure, or the restart cannot create an interface | No menu, HUD, notifications or briefing card for the rest of the game start. The chat says so once, and again on every open request. **Detection, the user's files, chat alerts, the chat briefing, alert sounds and the world highlight continue** |
| **Unavailable** | The interface could not start | As Stopped, from the start |

**Thread rule:** the driver records the client thread at the first call after `start`, because
`Runtime::initialize` runs on the injection worker. A call from another thread is logged once and counted;
it is not refused.

### 3.4 Frozen references (made before anything was removed)

From the baseline `e4712df` (1.0-dev.28) with the harness additions of plan §4.1 and §10. Each freeze ran
both interfaces and required them equal; the reference mode was proven reproducible beforehand (80 of 80
determinism sweeps).

| Reference | Content | Frozen |
|---|---|---|
| `tests/fixtures/ui-reference/pages.json` | 1 214 captures: 62 views × 9 themes × scales 0.8 and 1.4, every view at 1.0 (theme 0), 17 key sequences × 2 scales, 2 search-corpus runs. Each capture keeps its frame digest and every probe (state, focus, labels, search), 545 distinct probe bodies. 424 captures show the version or the tick cost: their frozen digest is the reference-mode frame, and the two interfaces were compared on the real-version frame plus the probes with the version substituted | C++ = Rust on every capture (frozen on AMD Radeon(TM) Graphics, driver 24.10.20) |
| `workflows.json` | 13 workflows and the untouched state: masked `marks.json`, settings, the records folders (each file as its masked name and SHA-1), host actions, the navigation state | C++ = Rust on all 14 |
| `gallery.json` | 774 captures of the 10 gallery scenes × 9 themes × scales 1 and 1.5 (raw-RGBA SHA-1); 49 hostile scenes refused | C++ = Rust on all 774 |
| `settings-declarations.txt` | 283 declarations in registry order | From the baseline preview |
| `tests/test-parity.json` | `ui_logic` retired: its 5 tests' last C++ run | `--counts` of the baseline |

Pixel digests depend on the renderer. On another renderer the probes still hold, the pixels are
reported as not comparable, and `--anchor` re-records them from a build that matched (VALIDATION §15).

### 3.5 CI

| Gap | Now |
|---|---|
| The UI instruments compared C++ with Rust | They compare with the frozen references (CTest `page_parity`, `ui_workflows`, `toolkit_parity`, `ui_switch`; skipped with 77 without FBOs) |
| Hosted runners skip every UI instrument (no FBOs) | **Partly closed**: `ui_declarations` needs no OpenGL and runs everywhere. **Open** (TECH_DEBT): the pixel and probe instruments need a GPU; a no-FBO path in the Rust renderer would let the probes run on software GL |
| Scale 1.0 never captured | Every view at 1.0 in the page reference |
| The client-thread rule was not checked | The driver's thread check |
| "C ABI 5"; the smoke rendered both interfaces | "C ABI 6"; Rust only |
| `test_parity` could not account for a removed suite | Retired suites |

## 4. Validation results

| # | Requirement | Result |
|---|---|---|
| V1 | Pages against `pages.json` | 1 214 captures (62 views, 17 key sequences, 58 queries): 1 214 frame digests and 4 240 probes compared, **0 differences**, 0 missing, 0 failed runs, 0 view repairs (on the frozen renderer, tolerance 0) |
| V2 | Workflows against `workflows.json` | 13 workflows and the untouched state: **0 differences**, 0 failed runs; each workflow made its expected changes |
| V3 | Gallery against `gallery.json` | 10 scenes, 774 captures: **0 differences**; 49 hostile scenes refused with a message |
| V4 | Settings declarations | 283 declared exactly as the frozen reference (`ui_declarations`) |
| V5 | Failure handling | `ui_switch`: default; `--ui cpp` / `--ui compare` refused; restart after a panic in a frame, an input and a command (a fresh interface draws, the menu open again on Overview, the failing input not replayed, the log names the cause, GL state equal); no re-announce (the failed interface had taken 50 alerts, the fresh one ≤ 1 new); Stopped (nothing drawn, menu closed, GL unchanged both times); Unavailable; the marks failure (the engine restarts, the interface keeps drawing); B1 (alerts 50 → 64 after the engine restart) — all hold |
| V6 | Highlight colors | `highlight.txt` (2 717 points from the C++ theme) = `vigil_rs_theme_highlight` bit for bit; independence of the accent and higher contrast proven by a test |
| V7 | Moved code is the code that ran | The moved files are moved text (only includes, namespaces and the theme/accent name lists written out); V4; V1's labels probe |
| V8 | Binary | `Vigil.dll` "C ABI 6"; the link names no toolkit library (its inputs: `vigil_core`, `vigil_detection`, `vigil_services`, `vigil_shadow_core`, `vigil_shadow`, `vigil_services_driver`, `vigil_ui_driver`, `vigil_rs`), while `Vigil.exe` links `vigil_toolkit` and `vigil_core`; 5 296 640 bytes (−849 920); imports: 257 functions from 11 DLLs, **unchanged**; static TLS 136 bytes, 0 TLS callbacks (as the baseline); `Vigil.exe --self-check` passes |
| V9 | Nothing else changed | `engine_parity` (corpus, 1 000 generated scenarios, 300 marks scripts: identical), `services_mode`, `services_parity`, `test_parity` (with `ui_logic` retired: its 5 Rust twins match the record), `format_round_trips`, `ui_fixtures`, `shadow_mode`, the C++ suites; the corpus export's digest `BD8432B1…` equal to the baseline's |
| V10 | Gates | §4.1 |
| V11 | Falsification | §5 |

### 4.1 The final gate

On a fresh copy of the working tree (robocopy, no `.git`), built with the CI configuration in one
configure (`/W4 /WX`, NMake, Release, DLL, launcher, preview, `-DVIGIL_BUILD_RUST=ON`):

| Gate | Result |
|---|---|
| Build | 0 warnings (compiler and linker) |
| CTest | 20 tests. **19 passed in the gate run**: `ui_fixtures`, `detection`, `records`, `validation`, `format_fixtures`, `shadow`, `shadow_mode` (944 s), `features`, `services`, `services_mode`, `rust_tests`, `format_round_trips`, `test_parity`, `services_parity`, `toolkit_parity`, `page_parity` (952 s), `ui_workflows`, `ui_switch`, `ui_declarations`. **`engine_parity` timed out** in that run: `VigilParity --export` of the corpus wrote 7 of its traces and then made no progress for 80 minutes. The workflow re-freeze was running in parallel at the time. Re-run alone, it **passed in 645 s**: the corpus identical to the C++ engine's reference (2 912 full-state digests), 1 000 generated scenarios identical (525 982 frames, the generation deterministic), 300 marks scripts identical. The stalled step, run directly on the baseline and on this build, completes and gives the same output on both (SHA-256 `BD8432B1…`). The stall was not reproduced in three runs; recorded in TECH_DEBT |
| Rust | `cargo fmt --check` clean; `cargo clippy --all-targets -- -D warnings` clean; `cargo test --release`: 38 test binaries, 160 tests, 0 failures |
| `unsafe` | Only in `vigil-ui::sys` (51 occurrences) and `vigil-ffi::abi` (219); elsewhere only in doc comments |
| `Vigil.exe --self-check` | Passes |
| `validate_repo` | `metadata`, `links` (54 Markdown files), `golden` (600 frames), `engine-globals` (36 files): all pass |
| Binary (V8) | As in the table above |

## 5. Falsification

Plan §6.1, on the fresh copy. First a **control run**: the ten instrument invocations used below,
each on the unfaulted build, all exit 0. Then each fault, one at a time: planted, then the affected
target rebuilt (a build failure would void the fault; none failed), then the instrument run, then the
file's exact bytes restored. **13 of 13 caught.**

| # | Fault | Instrument | Caught by |
|---|---|---|---|
| 1 | An Overview label changed ("View status" → "View Status") | `page_parity --only overview` (theme 0, scale 1.4) | 6 of 6 frame digests differ |
| 2 | The top bar registers Close before the search field (Tab order) | `page_parity --phases keyboard` | The focus probes: 135 differences over the 17 key sequences |
| 3 | Search ranks by group before score | `page_parity --phases search` | The search probes: 24 differences (e.g. "records" no longer finds the Records page first) |
| 4 | Confirm writes the reasons in reverse | `ui_workflows --only marks` | `marks.json`: "Other" where "Reach" was frozen |
| 5 | A slider steps by twice its step | `ui_workflows --only settings-appearance` | `settings.txt`: `ui.blur` 1 instead of 0.9 |
| 6 | A moved declaration changes (a default in `ui_settings.cpp`) | `ui_declarations` | The diff names `ui.toastSeconds` `def=7` against `def=6` |
| 7 | The driver stops instead of restarting on the first failure | `ui_switch` | Restart in the frame, input and command; no re-announce; stopped (5 checks) |
| 8 | The Stopped interface still reports the menu open | `ui_switch` | Stopped |
| 9 | The frame guard skips restoring the projection matrix (on every frame, so also after a failure) | `ui_switch` | The GL-state comparisons: restart in the frame, input and command; the marks failure; stopped (5 checks) |
| 10 | `vigil_rs_theme_highlight` truncates instead of rounding | `cargo test -p vigil-ffi --test ui_abi` | The `highlight.txt` fixture test |
| 11 | The toggle knob drawn one pixel to the right | `toolkit_parity` (themes 0 and 4) | 124 of 172 captures differ |
| 12 | A `ui_logic` twin loses an expectation | `test_parity` | "ui_logic / keyboard focus order: 5 Rust expectations, C++ has 6" (the retired record) |
| 13 | The restarted interface replays the failing input | `ui_switch` | Restart in the input: the replayed Ctrl+3 leaves the fresh interface on Records, not Overview |

## 6. Roadmap corrections

Made in RUST_PLAN §7 and P7C_PLAN §7/§8:

1. **P7C completion is split into P7C-1, P7C-2, P7C-3.** P7 completes with P7C-3.
2. **The C++ toolkit is removed in P8, not P7C.** The launcher draws with it. P8 ports the launcher's
   window onto `vigil-ui` and removes `src/ui`, the preview's GL helpers and `VigilUiFixtures`' C++ side,
   which freezes `crt`, `themes`, `motion` and `highlight`.
3. **The runtime's reads of the engine move in P7 (P7C-2), not P9.** P9 then ports runtime logic that
   already reads Rust data.
4. **"C++ UI removed"** in P7C's exit criteria now reads: the C++ interface removed (P7C-1); the engine
   model and the views removed (P7C-3); the launcher's toolkit with P8.

## 7. Deviations from the plan

Recorded in P7C_COMPLETION_PLAN §10. In short:

| Plan | As implemented | Why |
|---|---|---|
| 27 files removed | 28 (the list was complete, the count wrong) | Miscount |
| `--fixed-clock` fixes the labels' clock | `--reference`: the detection epoch overridden for the tools, the world band cleared each frame, a fixed version ("1.0-reference"), log tail times `00:00:00`, tick cost 0 (command 16) | A determinism sweep found five run-to-run sources the plan missed; with them fixed, 80 of 80 sweeps reproduce |
| Reference directories | Three JSON files; the records folders kept as name + SHA-1, the writing version masked | Size: whole profiles made `workflows.json` 13 MB (now 160 KB), and the version would have failed the check at the next bump |
| Declarations checked by `ui_workflows.py` | Their own CTest, `ui_declarations`, which runs on hosted runners | Closes part of the CI gap |
| Thread recorded at `start` | At the first call after `start` | `start` runs on the injection worker |
| Restart keeps what was announced | Command 17 (resume) | Otherwise every alert in the engine's list would be announced again |
| `keyName` to `chat_language`; the launcher used nothing from `widgets.h` | `keyName` to `src/core/key_names` | The launcher uses it (the menu-key line); the first build found it |
| 11 toolkit files kept | 12: `anim.cpp` holds the motion level moved from `widgets.cpp` | The first link found it |
| V6: every accent × both contrasts in the fixture | 13 themes × 209 confidences; the independence from accent and contrast proven by a Rust test | Fixture size; the independence is structural |
| V5: Stopped refuses open requests "with the notice" | The preview proves Stopped; the chat notice is the runtime's, checked live (L27) | The preview does not run the runtime |

## 8. Is P7 complete?

**No.** P7A ✅ and P7B ✅ are complete, as are P7C's switch, its live item (L26) and P7C-1. P7C-2 and
P7C-3 remain. P7 completes when P7C-3 meets its exit (RUST_PLAN §7).

## Readiness for P8

**May P8 begin immediately? No.** The roadmap allows P8 only after P7 is complete (P7C_PLAN §7,
RUST_PLAN §7), and P7 is not complete. Nothing in P8 depends technically on P7C-2 or P7C-3: the
launcher reads neither the view nor the model. The order still matters for two reasons:

* P8 is a switch (a new `Vigil.exe`: extraction, handshake, injection, the window). P7C-2 is a switch
  too. Two switches in one release would leave a live failure without a clear cause, and the project's
  rule has been one switch per live item.
* P7C-2 changes the DLL's ABI. P8's handshake and self-check bind the exe to the DLL's build and ABI.
  Doing P8 on a settled ABI avoids porting the handshake twice.

**What remains before P8:**

1. **Release P7C-1** (the user commits and releases) and run **L27** (the Rust interface alone; the
   highlight's colors from the Rust theme; restart and stop never seen in normal play).
2. **P7C-2**: plan, implement, release; live (L27 if it ships in the same release as P7C-1, otherwise
   its own item); one release without regression.
3. **P7C-3**: remove the view and the model; every instrument green against the frozen references.
   **P7 complete.**

**Recommended roadmap changes** (made in RUST_PLAN §7 except the last two, which are the user's call):

* The four corrections of §6.
* **P8's exit gains** the launcher window against frozen captures of the C++ one. Freeze those captures,
  like this pass's references, before `src/ui` is deleted. Freezing them during P7C-3 costs nothing
  and de-risks P8.
* **Optional, the user's decision:** ship P7C-1 and P7C-2 in one release with one live item (L27
  extended with chat alerts, the briefing, highlights and `/vigil <player>`). This saves a release
  cycle. The switches do not conflict: P7C-1 removes the interface, P7C-2 switches the runtime's data
  source. Not done here: it changes what L27 must cover.
* **Optional:** let P8's offline work (the launcher's window on `vigil-ui`, the frozen launcher captures)
  start during P7C-3's release, with P8's switch shipping only after P7 is complete.

**Remaining risks:**

| Phase | Risk | Mitigation already in place / to plan |
|---|---|---|
| **P8** | The launcher's window on `vigil-ui` needs a windowed WGL path outside the DLL (the Rust toolkit has only ever drawn inside the game's context or an offscreen FBO) | The preview's hidden-window context (`vigil-preview`) is that path in miniature; the toolkit fixtures and the gallery anchor the drawing |
| P8 | Antivirus heuristics on a new Rust injector (process access, remote thread, resource extraction) | AV spot checks are in P8's exit; keep the C++ launcher's call sequence; static CRT already proven |
| P8 | Build-ID and ABI handshake between `Vigil.exe` and `Vigil.dll`; the `--self-check` parity | The self-check is the exit instrument; the build-ID trap (two configures) is documented |
| P8 | Removing `src/ui` takes the C++ side of `VigilUiFixtures` (`crt`, `themes`, `motion`, `highlight`) | Freeze them (as `sounds.txt` was); the Rust tests keep reading them |
| P8 | Pixel references are renderer-bound | `--anchor` re-records them; the probes hold on any renderer |
| **P9** | JNI is unsafe by nature: the unsafe surface grows beyond `vigil-ui::sys` and `vigil-ffi::abi` | One new confined unsafe module, as the two existing ones; the confinement check extended |
| P9 | Bindings to obfuscated Lunar classes across versions; two versions live | The bindings table, fallbacks and binding report are P9's exit |
| P9 | The settings registry (C++ since P1) and the runtime's logic move together, the largest behavior surface left | P7C-2's queries give the runtime Rust data first; the declaration reference (V4) and `config.json` round trips guard the registry |
| P9 | After P7C-3 there is no C++ view to cross-check the runtime's reads | P7C-2's offline equality (every query = the view's answer over the golden trace, the corpus and the generated sessions) is the last cross-check: make it thorough |
| **P10** | DllMain, IAT and WndProc hooks in Rust: loader lock, panics across hooks, unwinding into the game | The panic containment of every ABI entry; the frame guard; Rust code in DllMain kept minimal |
| P10 | Static TLS and TLS callbacks: today 136 bytes and 0 callbacks (V8). Rust thread-locals with destructors can add a TLS callback, which matters for manual mapping and injection | V8's TLS check in every gate |
| P10 | Overlay compatibility (L12) and a week without crashes | Live only. Plan a longer live window |
| All | CI cannot run the pixel and probe instruments (no GPU on hosted runners) | Local gates run them. A no-FBO path for the probes is in TECH_DEBT |
| All | The live checklist depends on the user's sessions | Each switch keeps its own live item |
