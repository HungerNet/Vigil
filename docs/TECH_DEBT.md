# Technical debt report

Last reviewed in the Rust P8 completion pass (L13 passed on 1.0-dev.31; the C++ launcher, the C++ toolkit and their harness and fixtures tool removed; P8 complete). Long-term direction: [RUST_PLAN.md](../RUST_PLAN.md).

## Introduced deliberately in Rust P9 Stage 1 (accepted)

| Item | Why | When to revisit |
|---|---|---|
| Two game runtimes are in `Vigil.dll` (Rust drives since 1.0-dev.34; C++ with `diagnostics.runtime: 1`), with the hidden switches `diagnostics.runtime`, `jniShadow` and `recordTape` | The C++ runtime is the reference and the fallback of the switch release, until L31 | P9 Stage 3 (the C++ runtime and the shadow go) |
| **A new taskbar pin still reads "Vigil 1.0-dev"** on 1.0-dev.34 (Windows 11, build 26300), although its release notes say otherwise. The shortcut, its description and the program's description hold the full version. The button keeps its label when the shortcut is renamed, with or without the space at the end, and when Windows is told that it changed; the pin of 1.0-dev.33, whose names had no space, read in full on the same day | The fix was tested on the names, not on a real taskbar button | 1.0-dev.35: find where the button takes its label from, and check the fix on a real pin before the release |
| The C++ suites `host`, `shadow` and `services` still run beside the Rust runtime's own tests; only the failure policies were ported now | The C++ code they test still ships | P9 Stage 3 |
| Strict replay does not compare the wall-clock stamps and addresses inside the Status page's log lines | Neither is on the tape, and the lines themselves are compared where they are written | — |
| In the probe game the trace switch, *Copy report* and *Open folder* are not exercised | They would replace the clipboard and open Explorer on the machine that runs the tests | L30 (LIVE_VALIDATION §6.11) covers them |
| The runtime's CTests need `VIGIL_BUILD_RUST` and a JDK, so CI does not run them | CI has no JDK step; the fresh-copy gate runs them locally | P9 Stage 2 |

## Found in L30's live sessions (P9 Stage 2), left as they are

| Item | Why it stays for now | When to revisit |
|---|---|---|
| **"matches" in the diagnostics report counts too many.** Leaving a game counts one more match for every world change that follows within 500 ms: the change resets the match, but the context, read from the sidebar only every 500 ms, still says "in game" (`matchtracker`, `game/context`). On L30's C++ tape two SkyWars games count as 5; a lobby change made three world changes in 0.1 s | Both runtimes count the same, and strict replay compares them. Only the number is wrong: the briefing waits 3 s and then asks again whether a match is running | After P9 Stage 3: forget the context when the world changes, with a test of its own |

## Found in the Rust P9 audit (P9_PLAN.md §1.5)

| Item | Why it stays for now | When to revisit |
|---|---|---|
| **After some failed calls into Java the runtime makes another one before it clears the exception** (found by the planted JNI failures, VALIDATION §17). For example `getPotionID` then `getAmplifier`, `List.get` then the next `List.get`, a block position's `NewObject` then the next, `getItem` then `getActivePotionEffects`. JNI does not allow it; CheckJNI warns, and the JVM in the probe went on every time | The C++ runtime does it, and the Rust runtime must do the same to be compared with it. It needs a game method to throw, which no session has shown | After P9 Stage 3, in the Rust runtime alone: a reviewed change of the recorded calls |
| **`Runtime::shutdown()` has no caller** (`src/game/runtime.cpp`; nothing in `src/platform` invokes it). At game close a recording trace is not stopped with its reason, the engine host does not flush the cross-session history or log "the Rust engine stopped with the game …", the registry gets no final save (its debounced save covers changes older than 1 s), and the services driver is not shut down (its destructor runs at process exit). L28/L29 listed that log line as expected (note added to LIVE_VALIDATION §2) | P9 ports behaviour, not improvements (RUST_PLAN §11.3), so its tapes compare like with like (P9_PLAN D13). An orderly close needs DLL-detach or JVM-shutdown-hook handling, which is platform code | **P10**, Stage 3 ([P10_PLAN.md](../P10_PLAN.md) §3: what is lost is measured first; then a Java shutdown hook and a flush when the window closes) |

## Introduced deliberately in the Rust P8 completion (accepted)

| Item | Why | When to revisit |
|---|---|---|
| The launcher's references and the UI fixtures are **frozen** with no C++ generator left (`tests/fixtures/launcher-reference`, `tests/fixtures/ui`); re-recording a launcher reference from C++ needs a build of 1.0-dev.31 (`--freeze --cpp-dir`), and `catalog.txt` cannot be re-recorded at all | The C++ launcher and toolkit are gone (RUST_PLAN §11.4 allowed it after L13). As every earlier completion's references: an intended change edits the reference in review | — |
| The launcher's frame-cost budget is checked only on the machine `perf.json` was recorded on (renderer and CPU), or against a 1.0-dev.31 build given with `--cpp-dir`; elsewhere the cost is reported | A frozen frame time is machine-bound; the P7C precedent retired its cost tool entirely | When the frame changes deliberately, or another development machine is used (`--freeze-perf --cpp-dir` there) |
| The frame-cost budget (1.10× the frozen C++ cost, total over 49 scenes) catches a regression beyond it every time but one near it only usually: falsification K16 (40 µs of CPU per frame, +11–17 % measured) was caught in 3 of 4 runs, K16b (80 µs) in 2 of 2; the clean build measures 1.02–1.03× | A timed budget on a GPU-bound frame: CPU work partly overlaps the GPU's, and timing noise is a few per cent. The frames themselves are checked exactly (0 differing bytes) | If a tighter cost check is needed: more frames per run, or a CPU-only timing of `draw_frame` |
| The Rust worker's and window's panic boundaries have no C++ counterpart (the C++ launcher had none: an exception on its worker ended the process) | An intended difference, proven by unit tests (VALIDATION §16) rather than parity; no frozen reference covers a panic | — |

## Introduced deliberately in the Rust P8 switch (accepted)

| Item | Why | When to revisit |
|---|---|---|
| ~~**Two launchers exist**~~: `Vigil.exe` (Rust) and `VigilLauncherCpp.exe` (C++) with the C++ toolkit, harness and `vigil_launcher_cpp` | Resolved: removed at the **P8 completion** (P8_COMPLETION_PLAN.md) after L13 passed on 1.0-dev.31 | — |
| Injection into the real game, the real runtime's handshake, the window on real monitors, the taskbar and antivirus products are proven only live (**L13**); offline the flows run against a probe game with `Vigil.dll`'s handshake code and test runtimes | A real Lunar Client cannot run in the instruments; the probe uses the DLL's own `runtime_guard.cpp`, so the cross-language handshake is proven, not imitated. **L13 passed on 1.0-dev.31** | Each release (L13 stays the launcher's per-release check, LIVE_VALIDATION §6.10) |
| The "Windows denied access to the game process" branch (`OpenProcess` fails) is proven by review only | An offline process the launcher cannot open needs another integrity level or account; the branch is two lines and identical. Not exercised by the 1.0-dev.31 L13 report (optional item) | L13 (optional item: Lunar as administrator) |
| `--self-check` passes a runtime with this build's version and build but other bytes | The C++ launcher's checks, kept; CI compares `runtimeSha256` with the DLL it built, and the extraction verifies the hash at run time | — (the CI step covers it) |
| The Rust launcher writes "could not inspect pinned taskbar shortcuts (error 2)" when there is no pinned-taskbar folder, as the C++ launcher did (MSVC's `is_directory` reports a missing folder as an error) | Behaviour is ported, not improved, in a switch (RUST_PLAN §11.3); the line is harmless and the flows reference contains it | After the P8 completion, if wanted: drop the line for a missing folder (a reviewed change of `flows.txt`) |
| A runtime failure reason is read as UTF-8 (lossy); the C++ launcher passed the bytes through | They differ only for a reason cut inside a multi-byte character at 511 bytes; the runtime writes UTF-8 | — |
| Paths stay UTF-16 in the Rust launcher; the C++ launcher narrowed some to the ANSI code page (P8_PLAN §1.4 A4) | An intended fix: with a profile folder outside the code page the C++ launcher could fail; the Rust one cannot. Not comparable with C++ (the instruments' folders are ASCII) | — |
| The launcher's frame digests (`tests/fixtures/launcher-reference/render.json`) are **renderer-bound** (recorded on one AMD driver); the probes are not | As the interface's references (VALIDATION §14) | Anchor another renderer with `--anchor` when one is used |
| SHA-256 and `lexically_normal` are reimplemented in Rust (the C++ launcher used BCrypt and MSVC's `std::filesystem`) | No dependency, no BCrypt binding for one hash; both proven: SHA-256 against the standard vectors and every runtime file of the flows, `lexically_normal` against 27 pairs recorded from MSVC | — |
| The workspace's `cargo build --release --bins` also builds the two launcher binaries, without resources or version (unused) | Cargo builds every binary of a member; the product's are the `launcher` profile's | — |
| CI runs every launcher instrument but the frames (hosted runners have no framebuffer objects) | As the interface's GL instruments; the frames run in every pass's local gate | As VALIDATION §6's known gap |

## Introduced deliberately in the Rust P7D completion (accepted)

| Item | Why | When to revisit |
|---|---|---|
| Format fixtures without a C++ generator any more are **frozen**: `tests/fixtures/formats/checks.json`, `check-catalog.json`, `inputs/profile/session-*.json` and the canonical files of the outcome, marks and profile formats (`canon/{outcome,marks,profile}`); `VigilFormats` regenerates only what C++ still writes (JSON, traces, configuration documents, the CRT and container tables) | Their C++ writers were the engine model (P7D_COMPLETION_PLAN C2). The Rust suites still check every one of them (`vigil-formats/tests/fixtures.rs`, `vigil-detection/tests/declaration.rs`, `sinks.rs`) | — (a deliberate format change replaces the fixture in its pull request, reviewed) |
| The marks scripts compare `vigil-parity` with the C++ marks store's **frozen** record (`marks-300-20261128.txt.gz`), no longer with a live second implementation | The C++ store was the engine model's; the Rust store is the product's (C3). Run twice: deterministic | — |
| `VigilParity` takes the checks' ids and Sensitivity presets from the committed `checks.json` instead of the engine | No C++ declaration remains; the Rust suites prove `checks.json` = the Rust engine's checks, and a wrong preset changes every preset variant's line (falsification F11) | P9, if the registry's presets move into the Rust declaration document |
| `vigil_rs_engine_edit_marks` and `vigil_rs_engine_parity` are in `Vigil.dll` although only the tools call them (as `dump` and `digest` already were) | The offline harnesses must drive the product's code (the interface's `apply_edits`, `vigil-parity`'s readouts) through the DLL's ABI; both are panic-contained and refuse malformed input | P9 (the host in Rust: the tools then call the crates) |
| Diagnostics keeps the row label *Engine view* (now "direct · N reads" / "off"); the preview still shows "in game only" | Every frozen page reference stays valid (the label is in the captures); the value no longer describes a copy | The next deliberate refresh of the page references (P8 or later) |
| The host reads the configuration's digest from the Rust engine after **every** call (one more ABI call per frame) | The view used to catch a Rust engine running another configuration; without it the host checks directly (falsification F15). Cost within the host's budget (docs/RUST_P7D_COMPLETION_REPORT.md §5) | — |
| `"diagnostics.viewQueries"` may stay in users' `config.json` | Unknown keys are kept and written back (format rule); it does nothing | — |
| The C++ host code the retired suites also tested — the settings registry, the configuration documents and binding, traces — is tested by a C++ suite (`host`) with no Rust twin | It is host code that P9 moves; its expectations would otherwise have been dropped with the model's suites (P7D_COMPLETION_PLAN A5) | **P9** (the registry and the runtime in Rust: the suite moves with them) |
| The C ABI is version 8 (`vigil_rs_engine_edit_marks`, `vigil_rs_engine_parity`; `vigil_rs_engine_view`, `_set_user_marks`, `_set_marks`, `_load_history` removed) | Removing functions is an ABI change (§11.5); every other function and struct unchanged, the layout digest unchanged | — |

## Resolved in the Rust P7D completion

| Item | Resolution |
|---|---|
| ~~The view and the engine model stay one more release~~ (P7D switch, below) | **Removed**: the C++ engine model (`src/detection` `engine`, `session`, `match`, `roster`, `evidence`, `combat`, `check`, `checks/*`, `marks`, `snapshot`, `replay`), the view (`src/shadow/view.*`, `vigil-detection/src/view.rs`), its digests and dump (`src/shadow/digest.*`, `dump.*`), the checked reference (`view_reference.*`) and the fallback (`diagnostics.viewQueries`), `VigilReplay`, `runtime_reference.*`, `engine_world.h` and the three model suites (retired against their records) — 45 files, 7 336 lines |
| ~~The comparison costs one Rust query round and one view build per engine call~~ | Gone with the view |
| ~~The engine declaration exists twice in the build~~ | Only the Rust engine's remains (`vigil_rs_schema_document`) |
| ~~`SettingsSync::sync(Engine&, registry)` stays~~ | Removed with the model, with `settingFor`, `applyPreset` and `isPresetControlled` |
| ~~`tools/shadow/runtime_reference.*` keeps the pre-switch runtime code~~ | Deleted; the frozen `runtime-outputs.txt` stands alone (`shadow_runtime`) |
| ~~`detection::EngineAccess` is a friend of the model~~ (P5) | Gone with the model |
| ~~The ABI's shadow-role functions (`set_marks`, `load_history`) remain unused~~ (P5 completion) | Removed in ABI 8 |
| ~~The marks the user edits are edited on the view's C++ marks store, then pushed~~ (P5) | The interface edits the Rust engine's marks itself (since P7C); the host's push and the stopped host's C++ store are gone (the interface's standby store saves edits when no engine runs) |
| ~~`Fifo`/`Series` count pushes and replacements for the view~~ | The counters are gone with the view; the wrappers still allow only the C++ engine's mutations |

## Introduced deliberately in the Rust P7D switch (accepted)

| Item | Why | When to revisit |
|---|---|---|
| **The view and the engine model stay one more release**, now as the runtime's **checked reference** and the hidden fallback (`diagnostics.viewQueries`): after every engine call the host compares the three query answers with the view's (`shadow/view_reference.*`) | RUST_PLAN §11.4: the C++ side of a subsystem is never removed in the release that switches it. The runtime's chat alerts, briefing and highlight changed their data source; L28 checks them live | **The P7D completion** (after L28 passes): the deletions of [docs/RUST_P7D_REPORT.md](RUST_P7D_REPORT.md) §7 — no new design |
| The comparison costs one Rust query round and one view build per engine call (state and players; alerts only when new) | It is the reference; the runtime reads the cached Rust answers, so no read is paid twice. Measured within the frame budget (report §5) | **Resolved** (the P7D completion) |
| The engine declaration exists twice in the build: the Rust engine's (`vigil_rs_schema_document`, what the registry now registers) and the C++ model's (`Engine::initialize`, what the view declares) | The view is a C++ `Engine` and declares itself; the host proves the two equal at every start (`check_schema`) and the parse exact (`schemaToJson(schemaFromJson(doc)) == doc`) | With the model (the P7D completion) |
| `detection::schemaFromJson` accepts only the declaration's 12 known units (`config.cpp` `kUnits`): `ParamRange::unit` is a `const char*` the settings registry keeps for the process, and `src/detection` may hold no mutable global state (`validate_repo engine-globals`, which caught a first, interning version) | A unit the Rust declaration adds needs one line there; until then the host refuses the declaration at start (logged) | If `ParamRange` ever owns its unit string |
| `SettingsSync::sync(Engine&, registry)` (the old overload) stays | `validation_tests` (the registry binding against the model) still uses it | **Resolved** (the P7D completion) |
| The runtime's chat, briefing and highlight logic is C++ (`vigil_runtime`: `chat_language.*`, `alerts.*`) over the query answers; the interface draws the same language in Rust (`vigil-app/src/suspicion.rs`) | The runtime writes chat and draws the highlight itself through JNI; it is now pure, offline-tested code (`VigilShadow --runtime`) | **P9** (the runtime in Rust) |
| `tools/shadow/runtime_reference.*` keeps the pre-switch runtime code verbatim (reading the view) | V2's reference for this release; its outputs are frozen in `runtime-outputs.txt` | **Resolved**: deleted at the P7D completion; the frozen outputs stand alone |
| The preview's seed marks file and seed profile are frozen fixtures (`tests/fixtures/preview`), no longer written by the C++ model; outside `--fixed-clock` their dates read November 2023 instead of the run's day | The model wrote them; the preview must not need it. In reference mode (what every instrument uses) the bytes are identical to the baseline's | — (preview only) |
| The C ABI is version 7 (`vigil_rs_engine_query`, `vigil_rs_schema_document`, `vigil_rs_schema_warns`, digest kind 6) | Adding functions is an ABI change (§11.5); every ABI 6 function and struct unchanged | — (version 8 since the P7D completion, above) |

## Resolved in the Rust P7D switch

| Item | Resolution |
|---|---|
| ~~The runtime reads the view in 37 places~~ (P7C-1, below) | It reads the Rust engine: three queries and the declaration (ABI 7); `runtime.h` no longer includes the engine model |
| ~~The configuration reaches the Rust engine through the view~~ | The host owns it (`EngineHost::setConfig`), built against the Rust declaration |
| ~~The runtime's chat language reads the view~~ (P7C-1, below) | It reads the query answers, in a library without JNI that the offline harness runs |
| ~~The runtime's own logic (alert lines, briefing, highlight, hook trigger, `/vigil` lookup) was never tested offline~~ | `VigilShadow --runtime` (CTest `shadow_runtime`): 1 008 sessions, 28.5 million outputs against the pre-switch code and the frozen outputs |

## Introduced deliberately in Rust P7C-1 — the interface removal (accepted)

| Item | Why | When to revisit |
|---|---|---|
| **The engine model and the views stay** (`src/detection`'s state and declaration types, `src/shadow/view.*`, the view digests and checks, the full-state dump) | The runtime still reads the view in 37 places (chat alerts, marks flags, the highlight's players, `/vigil <player>`, the briefing, check names, the declaration, the configuration push); four tools and five C++ suites read the model. Moving the runtime's reads is a change of data source for live-only features — a switch of its own (P7C_COMPLETION_PLAN §1.3, finding A1; RUST_PLAN §11.4) | ~~P7C-2~~ **done in the P7D switch** (the runtime reads the Rust engine through queries, the view as the checked reference for one release; L28), then **the P7D completion** (the model and the views removed) |
| ~~**The launcher's C++ toolkit stays**~~ (`src/ui`, `vigil_toolkit`) and `VigilUiFixtures` | Resolved at the **P8 completion**: `src/ui` and `VigilUiFixtures` removed after its last build reproduced every committed fixture; the fixtures are frozen | — |
| The runtime's chat language (`game/chat_language.*`: tiers, glyphs, marks, the match briefing) is the C++ interface's code, moved; the interface draws the same language in Rust (`vigil-app/src/suspicion.rs`) | The runtime writes chat itself, from the view; the two halves are guarded by the labels probe (V1) and by review | ~~P7C-2~~ done in the P7D switch (the briefing and marks read from the Rust engine), P9 (the runtime's logic onto Rust data) |
| `keyName` (`core/key_names.*`) and the Rust `key_name` are twins | The runtime names keys in C++ (the C++ launcher did until the P8 completion); the interface and `Vigil.exe` in Rust (the flows' menu-key scenarios hold the C++ launcher's names, frozen) | P9 (runtime) |
| Frame digests in `tests/fixtures/ui-reference` are **renderer-bound** (recorded on one GPU and driver) | Rasterization differs across drivers; the probes, workflows and declarations are renderer-independent and always compared. Another renderer is anchored with `--anchor` from a build that matches on a known one (VALIDATION §14) | When a second development machine or a GPU runner is used: anchor it |
| **CI cannot run the interface's GL instruments**: hosted runners have only GDI's software OpenGL 1.1 (no framebuffer objects), so `toolkit_parity`, `page_parity`, `ui_workflows` and `ui_switch` report skipped; CI checks the interface through `ui_declarations`, the Rust tests and the retired-suite record | Every pass's local gate runs them on a GPU; nothing in a release is unchecked by that gate, but a pull request is not checked by CI | A no-FBO capture path in the Rust renderer (blur and captures into the back buffer), or a GPU runner — then make the UI job required |
| The references were frozen in **reference mode** (fixed clock and record dates, world band cleared, fixed version, masked log times and tick cost); the captures that show the version or the tick cost (`version_views`) are reference-mode frames, proven equal to the C++ interface's by their probes | Without it nothing in a capture is reproducible (P7C_COMPLETION_PLAN §10) | — (harness only: `--reference` and commands 16, the epoch override and `setReferenceMode` are never used in the game) |
| `workflows.json` keeps each records file (profiles, exports, imports) as its masked name and a SHA-1, not its text | The whole files made the reference 13 MB; a digest names the differing file, and the run's own dump (`--work`) holds the new text — but the C++ interface's text of that file is gone | — (a difference is diagnosed from the dump and the workflow's script) |
| **An unexplained stall of `engine_parity`** in the P7C-1 gate run: `VigilParity --export` of the corpus wrote 7 traces, then made no progress until the CTest timeout (80 min). Another instrument was running in parallel | Not reproduced: the same step run directly on the baseline and the P7C-1 build completed with identical output, and the test run alone passed (645 s). `VigilParity` was not changed by P7C-1 | If it recurs: capture a dump of the stalled process (threads, open files) before killing it; suspect file locking by a scanner or a parallel job before the tool |
| `tests/fixtures/ui/sounds.txt` is frozen (no generator) | Its C++ generator (`sound.cpp`) was removed; the Rust sounds are still checked against it | — |
| A stopped interface leaves the game without menu or HUD until the next game start | The rule of the engine and the services: restart once, then stop; a third interface instance would risk a failure loop on every frame. Detection, chat alerts, the briefing and the highlight continue; open requests are answered in chat | If L27 ever reports a restart |
| `UiDriver` logs and counts calls from another thread instead of refusing them | Refusing could leave the menu stuck on a host with an unexpected threading model; the count shows in the driver's status | P9 (the runtime's threading in Rust) |
| The C ABI is version 6 (`vigil_rs_theme_highlight`; interface commands 16 fixed tick cost — harness only — and 17 resume) | Adding a function is an ABI change (§11.5); every ABI 5 function and struct unchanged | — (version 7 since the P7D switch, above) |

## Resolved in Rust P7C-1

| Item (from the P7C switch) | Resolution |
|---|---|
| ~~**Two interfaces exist in `Vigil.dll`**~~ | **Removed**: the C++ interface (21 files), its widgets and sounds, the C++ gallery, `ui_logic_tests`, `ui_cost.py` (28 files, 9 215 lines); `diagnostics.cppUi` no longer registered (a `config.json` that holds it keeps it; it does nothing) |
| ~~The C++ App follows the Rust interface every frame~~ | Removed with it; the highlight's colors come from the Rust theme (ABI 6), kept current by the interface's idle frames |
| ~~After a take-over the C++ interface opens on Overview~~ | No take-over: a fresh Rust interface reopens on Overview (P7C_COMPLETION_PLAN §3.3) |
| ~~The preview gives both interfaces one wall clock per frame and clears the world in compare mode~~ | One interface; reference mode replaces compare mode (above) |
| ~~Two UI toolkits exist~~ (P7B) | The C++ toolkit's widgets and sounds went in P7C-1, its drawing core at the P8 completion |

## Introduced deliberately in Rust P7C — the switch (accepted)

| Item | Why | When to revisit |
|---|---|---|
| ~~**Two interfaces exist in `Vigil.dll`**~~ | — | **Resolved in P7C-1** |
| **The settings registry stays C++** behind the host bridge (declarations, values, revisions; writes through `Setting::set`) | ≈ 230 declarations owned by C++ code (engine binding, runtime, utilities, identity, the interface's — since P7C-1 in `shadow/ui_settings.cpp`) and the `config.json` file; moving it is not a UI change (P7C_PLAN D7) | With the runtime (P9), or earlier as its own step |
| Identity, the activity log, the live state, the runtime status and faces reach the Rust interface **through the host bridge** (`wire` records over C callbacks), not from their Rust owners | The identity façade is the services driver's checked copy (B2: reading the Rust handle from the UI would race a restart); the rest is C++ runtime data | P9 (identity directly from the services driver's Rust side; the runtime data) — not part of the P7D switch, which moved the *runtime's* engine reads only |
| ~~The C++ App follows the Rust interface~~ | — | **Resolved in P7C-1** |
| ~~The preview harness gives both interfaces one wall clock per frame~~ | — | **Resolved in P7C-1** (reference mode) |
| ~~The Rust interface's `ellipsize` is linear and its glyph tables use a multiplicative hash; the C++ toolkit's stay quadratic / `std::hash`~~ | Resolved: the C++ toolkit was removed at the P8 completion; the results were bit-identical (page parity) | — |
| The interface instruments need OpenGL framebuffer objects (CI reports them skipped) | As `toolkit_parity` | See P7C-1 above |
| The clipboard paths (import of a copied file, a path, JSON text; Copy actions) are proven by review and L26, not by an instrument | The harness must not read or replace the user's clipboard | A clipboard seam in `vigil-ui::sys` if they ever change |
| ~~After a take-over the C++ interface opens on Overview~~ | — | **Resolved in P7C-1** |
| The C ABI is version 5 (`vigil_rs_ui_*`, `VigilRsUiHost`, `VigilRsUiState`, which join the layout digest) | Adding functions and structs is an ABI change (§11.5); ABI 4 unchanged | Version 6 since P7C-1 (above) |

## Introduced deliberately in Rust P7B (accepted)

| Item | Why | When to revisit |
|---|---|---|
| ~~**Two UI toolkits exist**~~ — `src/ui` (C++) and `vigil-ui` (Rust) | Resolved at the **P8 completion**: `vigil-ui` is the only toolkit (the interface in `Vigil.dll`, the launcher in `Vigil.exe`); the gallery and the UI fixtures are frozen references | — |
| **`unsafe` in `vigil-ui/src/sys.rs`**: hand-written `extern "system"` bindings to Win32, WGL, OpenGL 1.x, GDI and winmm | The first Rust code that draws needs the platform; no dependency (P7B_PLAN D2). `unsafe` is denied in the rest of the crate, every block carries a `SAFETY:` note (`clippy::undocumented_unsafe_blocks`), GL entry points are `safe fn` only where they take values, never pointers | With the platform phases (P9/P10), which may consolidate the bindings |
| Four clippy lints allowed in `vigil-ui` (`approx_constant`, `excessive_precision`, `too_many_arguments`, `needless_range_loop`) | The port keeps the C++ literals (`3.14159265f`), parameter lists and index loops, as the engine port did with its expressions; rewriting them is what the proof forbids | Cleanup with the frozen references as the guard (any time; a re-anchor is never needed if the pixels hold) |
| ~~The registry-bound widgets (`settingRow`, `settingRowHeight`, `keyConflict`, `formatSettingValue`) and `copyToClipboard` stay C++~~ | — | **Ported in P7C** (`vigil-app/src/rows.rs`, `vigil-ui::sys`) |
| The gallery's numbers are bounded (±100 000) and polygons to 256 points | A scene file must not be able to ask for unbounded work (ear clipping is cubic in the worst case) or casts out of `int` range | — |
| ~~"uncertain finding language" (`ui_logic`) is host-only~~ | — | **Mirrored in P7C** (`vigil-app/tests/ui_logic.rs`); the C++ suite retired in P7C-1 |
| `toolkit_parity` needs OpenGL with framebuffer objects; hosted CI runners have only GDI's software OpenGL 1.1, so CI reports it skipped | The pixel proof runs on every developer build (CTest) and in every pass's gate; the fixtures, parser and `ui_logic` twins run in CI | If a runner with a GPU driver becomes available, make the UI smoke job (and the references) required |

## Introduced deliberately in the Rust P7A completion (accepted)

| Item | Why | When to revisit |
|---|---|---|
| **The removal shipped without an L24 report** (the "no regression for one release" of the switch) | The user's decision (P7A_COMPLETION_PLAN §1.2): the switch shipped in 1.0-dev.23, the removal in a later release (§11.4 holds), but no live run of the switch was reported. The release that carries the removal runs **L25**, which carries L24's checks; a regression found there is fixed in Rust — there is no C++ implementation to fall back to | L25 |
| A Rust failure **restarts fresh services once per game start**, then stops them; a restart loses the identity state (resolved owners, counters) and the utilities' state (a scheduled `/who`, a party batch) | Without C++ services there is no take-over partner; a fresh service is what the engine does since the P5 completion. Players are observed again as the game sees them (at the latest after the next world change), so lookups are repeated | — |
| The **frozen reference holds digests** for most sessions (`tests/fixtures/services-reference`: one line per session, 100 + 50 sessions in full) | The full streams are 65 MB (13 MB compressed); a digest names the differing session, and `services_reference.py diff` the line for a session held in full. A difference in another session is diagnosed by regenerating it (its stream is written) — but its C++ lines are gone | — |
| `uuidVersion` and `normalizeUuid` stay C++ (the Players page shows the UUID version of a player the identity service has not seen) | Pure, 20 lines; checked against the frozen `parsers.txt` (`VigilServices --fixtures`) | With the UI (P7C) |
| The C ABI keeps the engine's unused shadow-role functions (`set_marks`, `load_history`) | Dropping them is an ABI change (§11.5) for no behavioral gain (as decided at the P5 completion); the services needed no ABI change at all (ABI 4) | At the next ABI version that is needed for another reason |

## Introduced deliberately in Rust P7A (accepted)

| Item | Why | When to revisit |
|---|---|---|
| ~~**Two implementations of the services run in the game again**, roles exchanged: the Rust services drive, the C++ services are the standby~~ | RUST_PLAN §11.4 | **Removed at the P7A completion** (with the fallback mode, the P6 shadow and `diagnostics.servicesShadow`/`cppServices`) |
| `identity::Service::instance()` is a **façade** with a *driver*: its changing calls go to the Rust service, its reads read a **view** (a copy of the Rust state, applied in the Rust tap after every section and checked against the section's digest) | The C++ UI reads the identity service in 12 places (`find` per visible player per frame); a copy keeps those reads local and exact, as the engine view does since P5 | Kept at the P7A completion (only the view remains); gone with the C++ UI (P7C) |
| **Found at the P7A completion — a defect of the switch release:** with the hidden standby switch off (`"diagnostics.servicesShadow": false`) the Party Queue Detector never ran (the mirrors answered `active()` from a C++ object nobody called) | The default (standby on) was never affected | **Fixed at the P7A completion**: the clients read the getters from the Rust state (`aw.state`, `qp.state`); regression test in `services_tests` |
| **The HTTPS transport is C++** (`net::get`, WinHTTP), injected as the Rust service's fetcher through ABI 4 | Decided at the switch (P7_PLAN §3.5): the switch changes only which implementation decides; every byte on the wire is still produced by the code L5/L23 ran live; a Rust WinHTTP port would add unsafe Win32 FFI without an offline oracle | With the platform layer (P10), or earlier if `vigil-ffi` gains Windows bindings for the launcher (P8) |
| The Rust identity service calls back into the host (settings, transport, log, tap, clock) from its worker thread — the first callbacks across the C ABI | The threaded service needs the host's registry and transport; every callback catches every exception; `config`, `clock` and `tap` run under the Rust lock and never call it back (lock order: Rust → façade → standby queue) | — |
| A take-over (since the P7A completion: a restart) **never waits** for the Rust worker: its handle is freed, the worker finishes a request in flight against the abandoned state (one more request and, for a skin owner, one more "identity" log line), and the hooks it may still call are kept (a few hundred bytes, until the process ends) | Joining could block the game thread for up to the 8 s transport timeout | — |
| ~~After a difference the C++ utility objects are no longer fed~~ | — | Gone with the C++ services |
| `ServicesAccess`: the façade's driver and view (and, for the harness, private façades and the activity log's digest) | The only door into the façade's state (as `EngineAccess` for the engine model) | With the view (P7C) |
| `Activity` and `LiveState` stay C++ | UI data written by the runtime; nothing decides on them (P6 A9); their Rust twins are compared with them on every generated session (`VigilServices --reference`) | With the UI (P7C) |
| The C ABI is version 4 (the identity handle and `VigilRsIdentityHost`, which joins the layout digest) | Adding functions and a struct is an ABI change (§11.5); ABI 3 unchanged | The services shadow handle is the utilities' driving handle since the switch (not removable); see the P7A completion's ABI row above |

## Found in Rust P6

| Item | Risk | Recommendation |
|---|---|---|
| ~~**`identity::parseBedBreak` can throw.**~~ MSVC's `std::regex` gives up with `regex_error` (`error_complexity`) on a chat line with about a thousand unmatched `bed #` candidates (≈ 19 KB; measured, P6_PLAN A10); nothing caught it before the JNI native | — | **Fixed in P7A** (P7_PLAN §3.8): `Service::onChatLine` (live and in replay) catches the parsers' `regex_error` and treats the line as no counter line — what the Rust matcher answers; tested and falsified. In Rust mode the Rust matcher (linear, cannot throw) decides anyway. `parseBedBreak` itself is unchanged: `tests/fixtures/services/parsers.txt` keeps the documented divergence |
| ~~**`QueuePartyDetector::poll` never ends on a run of ids ending at `INT_MAX`**~~ | — | **Gone with the C++ services** (P7A completion); the Rust port's range terminates |
| `utilities::Activity` reads the wall clock itself | Only timestamps shown to the user; no decision depends on them | The identity service is Rust (its own clock, the same `GetSystemTimePreciseAsFileTime`); `Activity` stays C++ until P7C |

## Introduced deliberately in Rust P6 (accepted)

| Item | Why | When to revisit |
|---|---|---|
| ~~**Two implementations of the services run in the game**~~ (the P6 shadow) | — | **Removed at the P7A completion** |
| ~~`identity::Service` reads its settings once per locked section and has a tap~~ | — | Gone with the C++ services (the Rust service keeps both: its tap feeds the view) |
| ~~`friend struct ServicesAccess` in four utility classes~~ | — | Gone with the C++ services (the façade and `Activity` keep it) |
| **The HTTPS transport stays C++** (`net/http.cpp`, WinHTTP) | A shadow can never send a request (lookups would be doubled; Bordic keys are rate-limited), so a Rust transport could only be validated live after a switch | **Decided in P7A**: the C++ transport injected as the Rust service's fetcher (above) |
| The C ABI is version 3 (services added); the engine's shadow-role functions are still there | Adding functions is a change of the ABI (§11.5); nothing of ABI 2 changed (layout digest identical) | Drop the shadow-role functions at the next ABI version, as planned |
| Services digests exist twice (`src/shadow/services_digest.cpp`, `vigil-services/src/digest.rs`) | Since the P7A completion only the identity digests over the façade remain (the view check) and the activity log's (the harness) | With the view (P7C) |
| ~~The tap's events of the shadow are kept until the next pump~~ | — | Gone with the P6 shadow |

## Introduced deliberately in the Rust P5 completion (accepted)

| Item | Why | When to revisit |
|---|---|---|
| The C++ engine's outputs are a **frozen reference** (`tests/fixtures/engine-reference`, ≈ 450 KB) instead of a live oracle | No C++ engine remains to run; the reference keeps every comparison that ran against it (corpus × 416, 1 000 generated scenarios with sinks, marks scripts, 1 008 host sessions, the retired tests' counts) | It must change only with an intended behavior change (its README); from then on it describes the Rust engine. A generator or corpus change invalidates it too — regenerate with the change and say so |
| `src/detection` keeps the engine **model** (state types, the view's target) and the **declaration** (checks' `registerSettings`, global parameters) | The UI (C++ until P7) reads both; the declaration is proven equal to the Rust one (`engine-schema.json`, the registry dump in the corpus reference) | Gone with the C++ UI (P7): the UI reads the Rust declaration and state directly |
| A Rust failure restarts a fresh Rust engine **once** per game start, then stops detection (records kept) | Without a C++ engine there is no failover partner; a fresh engine is what P5 did without a standby in agreement. One restart bounds a deterministic failure | If a restart is ever seen live, find the cause first; revisit the count only with evidence |
| A failed engine's queued log lines and journal lines of the call it failed in are lost | They belong to the engine that failed; the fresh engine starts a new session | If it is ever seen live, have the host drain the log queue of a poisoned handle (an ABI addition) |
| The ABI's shadow-role functions (`set_marks`, `load_history`) remain in ABI 2, unused by the host | Removing them changes ABI 2's meaning (RUST_PLAN §11.5) for no behavioral gain; they keep their tests | Drop them in the next ABI version (when the host or the UI moves to Rust) |
| `diagnostics.cppEngine` / `diagnostics.engineShadow` may stay in users' `config.json` | Unknown keys are kept and written back (format rule); they do nothing | — |

## Introduced deliberately in Rust P5 (accepted)

| Item | Why | When to revisit |
|---|---|---|
| The UI reads a **view** — a C++ `Engine` holding a copy of the Rust engine's state — instead of the engine itself | The UI is C++ until P7; RUST_PLAN §6.1's record mirror. Incremental (only what changed), exact by construction, checked after every call | Removed with the C++ UI (P7) |
| `detection::EngineAccess` is a friend of `Engine`, `Session`, `MatchTracker`, `Marks`, `ConfidenceModel` | The view and the failover must set private state; five one-line declarations instead of public setters the engine never needs | **Kept at the completion of P5**: the view still needs it (it writes the model's private state, and the stopped host gives the marks store its path); gone with the view (P7) |
| The marks the user edits are edited on the view's C++ marks store (`Marks`), then pushed to the Rust engine, which saves them | The UI calls the C++ `Marks` API directly (`page_players`, `page_records`); the Rust engine owns the file and every engine-side mark change. Same file bytes as before (V5) | **Decided at the completion of P5:** the store stays (UI-side) and also writes the file when no Rust engine is left (Stopped, Unavailable); gone with P7 |
| In Rust mode the C++ engine runs beside the Rust engine (the standby): two engines per frame again | One release of live comparison and an exact failover partner (RUST_PLAN §6.3 with the roles exchanged). Cost ≈ 20 µs per frame (report V10), budgeted at 2 ms | **Removed** (completion of P5) |
| The view's confidence models carry only their displayed state (value, last detection), not the decay clock and gate window | The view never evaluates them; nothing in the UI reads more (audited) | Gone with the view (P7) |
| After a failover without a standby in agreement, the C++ engine starts a new session | It has no state to continue from; a new session is what `/vigil reset` does. With the standby (the default) the session continues exactly | **Superseded** (completion of P5): a fresh Rust engine starts the new session |
| A Rust panic in the middle of a frame can leave that frame's journal lines incomplete (the Rust engine wrote some, the standby has no journal path) | The standby takes over with the complete state and log; only the journal of that one frame is affected | **Superseded** (completion of P5): see the restart entry above |
| A Rust engine running another configuration than the UI's is treated as a failure (the view cannot equal it) | The host pushes and verifies every configuration change; a mismatch can only come from a fault | Since the completion of P5 a fresh Rust engine (given the UI's configuration) takes over |
| `log::DivertScope` (thread-local diversion of one log channel) in `core/log` | The standby's "detections" lines must not be written twice, but must be written if it takes over in the middle of a call | **Removed** (completion of P5; `core/log` is byte-identical to 1.0-dev.17's) |

## Introduced deliberately in Rust P4 (accepted)

| Item | Why | When to revisit |
|---|---|---|
| Two engines run in the game (the Rust engine in shadow mode beside the C++ engine) | RUST_PLAN §6.3: one release of live comparison before the switch. Cost measured offline (report V7); bounded live by a 2 ms/frame budget, a caught-panic stop and a hidden switch (`diagnostics.engineShadow`) | **Removed** with the C++ engine (completion of P5) |
| The C ABI header `src/shadow/vigil_rs.h` is written by hand (no `cbindgen`: no third-party crates) | Small, data-only boundary; checked at every start by a layout digest (sizes, alignments, every field offset) and an ABI version | If the ABI grows past a few structs, generate it (and admit the tool with a recorded reason) |
| Shadow digests exist twice (`src/shadow/digest.cpp`, `digest.rs`) and must list the same fields | Comparing the full text dump every frame is far too slow in a long session (megabytes); the twins are proven equal on every build (`engine_parity.py` `shadow` lines) | **Kept** at the completion of P5: the host checks the view against the Rust engine with them after every call; `engine_parity.py` still proves them twins. Gone with the view (P7) |
| The shadow stops comparing at the first difference of a run | After a difference the two engines no longer hold the same state; every later frame would repeat it. A run therefore reports at most one difference; the live criterion counts sessions | **Removed** with the shadow (completion of P5) |
| Rust's `std` adds imports to `Vigil.dll`: `bcryptprimitives.dll!ProcessPrng` (hash-map seeds), `api-ms-win-core-synch-l1-2-0.dll` (`WaitOnAddress`), `ntdll` (`NtWriteFile`, `RtlNtStatusToDosError`) and a few `kernel32` functions; the DLL grows by ≈ 0.8 MB; 112 bytes of static TLS, no TLS callbacks | What any Rust code in a DLL brings (RUST_PLAN §9, antivirus heuristics) | Recheck with common antivirus before P5; `ProcessPrng` disappears if the engine's one `std::HashMap` (the schema index) moves to a fixed hasher |
| `.cargo/config.toml` builds every Rust target with the static CRT (`+crt-static`) | The C++ side is `/MT`; one CRT in one DLL (RUST_PLAN §6.2). Every CRT fixture re-proves the engine under it | **Found in P5:** the file was never committed, so CI built against the dynamic CRT (P5_PLAN §1.3 A2). CMake now refuses `VIGIL_RUST_ENGINE` without it. **Committed** after P5 (`9deb582`) |
| A trace cannot carry non-finite numbers (written as 0) and does not record settings or marks changed mid-session | Pre-existing format limits; the shadow does not use traces (frames cross the ABI as `#[repr(C)]` mirrors, bit for bit), but a live difference is reproduced offline from a trace (LIVE_VALIDATION §6) | A trace format 2 with exact non-finite numbers and configuration/marks events, if a live difference ever needs it |

## Found in Rust P3B, left as they are (behavior-preserving pass)

| Item | Effect | Suggested fix |
|---|---|---|
| **Importing a crafted profile can terminate the process.** `SnapshotStore::uniqueId` names a profile after its save time through `localtime_s`; for a time it cannot represent (`savedAt` ≥ 3.25 × 10¹⁶ ms, or `1e300`, which casts to `INT64_MIN`) the CRT's invalid-parameter handler fail-fasts (`0xC0000409`, probed in P3B). Inside the game that would close Lunar | A hostile file from another person (Records → Import, or the imports folder) crashes Vigil and the game. Never seen in practice; no Vigil writer produces such a time | Treat a save time outside `0 … 32 536 799 999 s` like a missing one (use the current time), as the Rust port does; one line in `stampOf`/`uniqueId`, with a records test |
| `Engine::setConfig` (C++) accepts a snapshot of a *compatible* schema; the Rust `set_config` checks only the number of values (a Rust `EngineConfig` carries no schema) | None today: every Rust snapshot is built against the engine's own schema | **Addressed in P4** at the boundary: the ABI takes configuration documents (all parameters required), the shadow checks at start that both engines declare the same schema document, and after every change that the snapshots are equal bit for bit. The Rust `set_config` itself is unchanged |
| 129 tracked files are stored with CRLF in the index since the P3A commit (most fixtures, several docs, some Rust sources) | None: every reader strips `\r`; `VigilFormats check` compares without `\r` | Commit `.gitattributes` with `* text=auto` and `tests/fixtures/** -text`, then `git add --renormalize .` in a commit of its own |
| `Marks::save` does not check that the temporary file was fully written (`out << …` unchecked) | A full disk could replace marks.json with a truncated file | Check the stream before renaming (the profile store already does) |

## Introduced deliberately in Rust P3B (accepted)

| Item | Why | When to revisit |
|---|---|---|
| The Rust side reproduces MSVC `std::sort` (`msvcsort`) | `Marks::all()` and the profile list order equal keys the way MSVC's introsort does above 32 elements | After P5, a stable sort may replace it as a deliberate, reviewed change |
| Wall clock and local time are injected (`clock`); the default local time is UTC | Rust `std` has no time zones and the workspace allows neither `unsafe` nor dependencies | **Settled in P5:** nothing crosses the ABI. The Rust engine's system clock is the C++ engine's (`GetSystemTimePreciseAsFileTime` both); the only local time the engine's files need is the log timestamp, which the host's `core/log` adds. Local time returns when the profile store (UI-side, C++) is ported |
| A registry stand-in in the Rust tests (`vigil-testgen/src/registry.rs`) | Three engine-facing tests go through the C++ settings registry, which is host code | When `core/settings` is ported, replace the stand-in with the real registry |
| `tests/sim.h` hashes every frame a test feeds (`test_framework.h --counts`) | The test parity matrix proves each Rust test feeds the same frames as its C++ original | Kept: the C++ suites live on, driving the Rust engine through the host; remove with them (P7 or when the host is Rust) |

## Introduced deliberately in Rust P3A (accepted)

| Item | Why | When to revisit |
|---|---|---|
| Two engines (C++ drives the product; `vigil-detection` is proven identical) | The hybrid period (RUST_PLAN §6): P4 runs the Rust engine in shadow, P5 switches | **Done** (completion of P5, the release after the switch) |
| The Rust engine reproduces MSVC `std::unordered_map` iteration order (`hashorder`) | The order decides record order, evidence/detection ids, alert order and combat tie-breaks; reproducing it is what makes full-state parity possible | After P5, when no C++ engine remains, the order may be simplified (insertion order) as a deliberate, separately reviewed change |
| Expression-for-expression shapes (C++-style `max`/`min`/`clamp`, explicit `f32`/`f64` promotions, allowed clippy lints for manual range checks) | Port behavior first (RUST_PLAN §11.3) | Refactor after P5 |
| ~~Engine sinks not ported yet: history file, session journal, "detections" log channel, the UI-facing marks actions, profile capture~~ | Write-only or UI-side; none influences a decision (P3_PLAN §2) | **Resolved in P3B**: ported, and compared byte for byte with the C++ sinks on 1 000 generated scenarios and 300 marks scripts |

## Found in Rust P3A, left as they are (behavior-preserving pass)

| Item | Effect | Suggested fix |
|---|---|---|
| `VigilParity`'s FNV offset is `1469598103934665603`, one digit short of the FNV-1a basis `14695981039346656037` | None on behavior: it is a digest, and both tools use the same constant. Worth knowing before comparing digests with another FNV implementation | Leave (changing it would change every recorded digest); document, as here |
| `VigilParity` prints `MatchTracker::matchCount()` (`uint64_t`) with `%d` | Prints the low 32 bits; harmless below 2³¹ matches. The Rust dump mirrors it | Use `%llu` together with a format number bump of the parity output |
| `summarize` keys an outcome's players by name: of two records with one name, the later one wins | Outcome files of sessions with name collisions show one of the two players | Key by record key, with a `vigil-outcome` format bump |

## Resolved in Rust P1 (engine configuration)

| Debt | Before | After |
|---|---|---|
| Checks read thresholds through `Setting*` into the global registry | 248 live pointers into `Settings::instance()`; the engine's behavior depended on process-wide state | Immutable `EngineConfig` snapshot handed over between frames; only `detection/config_binding.*` knows the registry (CI-enforced) |
| Traces could only be replayed with default settings | — | `VigilReplay --config`; configuration documents round-trip exactly |

## Found in Rust P1, left as they are (behavior-preserving pass)

| Item | Effect | Suggested fix |
|---|---|---|
| `Setting::reset()` snaps to the step, but registration stores the unsnapped default. Indicator weights are declared as `float` (`0.8f` = 0.80000001192…), so "Reset check" stores 0.8, and `isDefault()` (1e-9 tolerance) then reports those weights as modified | After "Reset check", the reset button can stay visible and weights show as changed; detection unaffected beyond a 1e-8 weight difference | Declare weights as exact doubles, or make `isDefault()` compare after snapping; a deliberate change with its own golden review |
| `Settings::load()` assigns a JSON boolean to any setting type without clamping, and `strtod` accepts `nan`/`inf` | A hand-edited `config.json` can put out-of-range or non-finite values in the registry (the engine then runs with them) | Type-check booleans and refuse non-finite numbers on load |

## Introduced deliberately in Rust P2 (accepted)

| Item | Why | When to revisit |
|---|---|---|
| Two implementations of every file format (C++ and `vigil-formats`) | The hybrid period (RUST_PLAN §6); both are held to one contract by shared fixtures and CI round trips | Delete the C++ readers one release after the Rust side owns each format |
| A hand-written JSON layer in Rust instead of `serde` | Byte-identical output needs the C++ number rule and byte strings; zero dependencies | When no C++ writer remains, consider `serde` for new formats |
| Rust refuses hexadecimal float literals that the C++ parser (`strtod`) accepts | No Vigil writer produces them; documented in `tests/fixtures/formats/divergences.txt` | Never, unless a format starts using them |
| `.gitattributes` (with `tests/traces/** -text`) is untracked in this checkout | It protects the golden trace's exact bytes; every reader and test also tolerates `\r` | Commit it, and add `tests/fixtures/** -text` so CRLF test inputs keep their bytes (still open in P3B; see the CRLF row above) |

## Resolved in 1.0-dev.9

| Debt | Before | After |
|---|---|---|
| One library for pure and service code | `vigil_core` held detection, WinHTTP and identity threads | `vigil_core` / `vigil_detection` / `vigil_services` / `vigil_ui`, enforced by the linker |
| Copy-pasted test harness | Two suites with their own `EXPECT`, globals and `main` | `tests/test_framework.h`; simulator shared in `tests/sim.h` |
| No recorded-input regression path | Real sessions could not become tests | Trace format, `VigilReplay`, golden trace in CI, in-game recording |
| JSON lost precision (`%.6g`) | Values written and read back changed | Shortest exact representation |
| Settings dropped unknown keys | A downgrade or side-by-side version lost settings | Unknown keys kept and written back; `writtenBy` recorded |
| Marks overwritten regardless of format | An older build could destroy newer data | Format-guarded, read-only when newer or unreadable |
| Stale embedded runtime undetectable | NMake mtime trap could ship an old DLL silently | Build ID + self-check + hash comparison in CI |
| Release job with a write token on every run | — | Read-only by default; write only when publishing |
| Expectations implicit in prose | "the limit with 1.40x movement is …" | `EvidenceValue::Role` + derived `Envelope` |

## Resolved in 2.0

| Debt | Before | After |
|---|---|---|
| God function | `PumpMinecraftClientLogic`, 760 lines | `game::Runtime::pump`, an explicit pipeline of small steps |
| Monolithic bootstrap | `dllmain.cpp`, 4.1k lines | `platform/dllmain.cpp` + `platform/hooks.cpp` |
| Single-function anticheat | `RunAnticheatChecks`, 1.0k lines | Framework + one file per check |
| Settings via Java static fields polled over JNI | ~30 `GetStaticFieldID` reads per pump | Typed native registry, debounced atomic saves |
| Lost Java sources | 5 classes only as bytecode | 3 retained classes recovered to `java/src`, reproducible build |
| Network stack built on every CI run | libcurl | WinHTTP for the identity tools only |
| Stringly-typed state | `g_redState == "Ingame"` | `detection::GameContext` enum |
| Untestable logic | No tests | Suites + preview harness |

## Remaining debt (known, accepted)

| Item | Why it remains | Suggested next step |
|---|---|---|
| UI reads `PlayerRecord`s straight from the engine | Simple and fast in one process | **Done in P5:** the UI reads the view of the Rust engine (incremental, exact, checked every call) |
| `game/minecraft_util.cpp` still holds Bed Wars team-name helpers and unused legacy string utilities | Team-color resolution is tangled with them and proven in game | Extract a `TeamResolver`; delete the rest after live validation |
| `game/world_render.cpp` keeps the legacy JNI cache structure | Proven RenderGlobal hook path | Shrink after live validation |
| Immediate-mode layout uses hand-tuned constants per page | Speed of delivery | Row/column helpers if pages keep growing |
| Focus order follows drawing order | Matches reading order on every page today | Explicit tab groups if a page ever draws out of reading order |
| Fonts embedded as four static faces (~1.6 MB) | GDI renders static faces reliably | Subset to Latin (~70 % smaller) |
| Scroll state map in `widgets.cpp` grows with unique ids | Bounded in practice | Collect entries unused for N frames |
| UI smoke renders are informational in CI | Hosted runners have software OpenGL 1.1 only | Promote to required after a stable streak |
| No code signing | No certificate | Sign releases when one is available; SHA256SUMS meanwhile |
