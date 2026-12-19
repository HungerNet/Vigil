<p align="center"><img src="assets/brand/vigil-app-icon.png" width="96" alt="Vigil"></p>

<h1 align="center">Vigil</h1>
<p align="center">Cheat detection and player analysis for Hypixel on Lunar Client 1.8.9</p>

![Evidence Explorer](docs/images/evidence.png)

Vigil observes the players around you, measures their behavior against what vanilla Minecraft
allows, and reports only what it can explain. Every detection is backed by recorded evidence:
the measured values, the limits they were compared against and the reasoning that connects them.

## Use

1. Download **`Vigil-<version>.exe`** (for example `Vigil-1.0-dev.9.exe`) from the latest
   release. `SHA256SUMS` next to it lets you verify the download.
2. Run it. Vigil finds Lunar Client (start Minecraft 1.8.9 first, or it will wait for you),
   starts itself inside the game and confirms when it is active. If an older Vigil is already
   running in the game, it asks you to restart Lunar Client instead of loading a second one.
3. In game, press **Right Shift** (rebindable) or type `/vigil`.

That's all — there are no other files to keep track of. Vigil stores its settings and data in
`%LOCALAPPDATA%\Vigil` (Settings → Data opens it).

| In game | |
|---|---|
| Right Shift | Open Vigil. While a detection notification is on screen, opens that player. |
| `/vigil <player>` | Investigate a player (searches if they weren't observed this session) |
| `/vigil search <text>` | Search players, checks, settings and evidence |
| `/vigil status` · `/vigil records` · `/vigil reset` | Open Status · open Records · start a new session |
| Ctrl K or `/` (in Vigil) | Search everything |
| Tab · Enter · arrows (in Vigil) | Move between controls · activate · adjust sliders, choices and lists |

## What's inside

- **Eleven checks on one framework:** KillAura, Reach, AutoClicker, Velocity, AutoBlock, Speed,
  BHop, NoSlow, Scaffold (Keep-Y), Scaffold (Flat) and LegitScaff, each with independent
  indicators, a confidence model with decay and an evidence gate. Movement limits follow each
  player's real movement modifiers; measurements account for latency, lag catch-ups and server
  stalls.
- **Focused on your game:** Vigil knows lobbies, queues, matches and post-game. The roster shows
  the current game first; NPCs, bots and duplicate entities never appear or get analyzed. A short
  match briefing names the players worth knowing about.
- **Confidence you can read at a glance:** every player wears a halo — a ring that fills and grows
  heavier with Vigil's confidence — in the roster, profiles, notifications and the world.
- **Your conclusions, kept separate (Records):** confirm, watch or exempt anyone — a player in
  your game or any username. Search and review confirmations with reasons and notes; exempt friends
  so Vigil never judges them. Vigil never does any of this on its own, and your records never
  change its confidence.
- **Player profiles:** confidence over the session, what drives it and how it evolved; the
  evidence timeline with an inspector that shows, for every observation, what vanilla play would
  have produced, what was observed and why the difference is suspicious; behavior; identity.
  Save a profile, export it to share, import one you received.
- **Utilities:** Auto Who, Fast Buy, Party Detector, Party Queue Detector and the identity tools
  (skin and number denickers) — off until you turn them on.
- **Status:** a live view of every part of Vigil, plus a diagnostics report and trace recording for
  bug reports.
- **Yours:** nine themes plus a theme editor, rebindable shortcuts, full keyboard navigation,
  higher-contrast text, motion settings and optional quiet interface sounds.

## Privacy

No analytics, telemetry, usage tracking or automatic reports. The network is used only by the
denickers you enable, only for nicked players, and only with Mojang's public profile service and
(with your key) Bordic. Everything else stays on your computer.

## Antivirus

Vigil loads itself into the game process — the same technique every in-game mod loader uses — so
some antivirus products may warn about it. Vigil does not hide or obfuscate anything: it writes
one file, `%LOCALAPPDATA%\Vigil\runtime\Vigil-<version>.dll`, never asks for administrator
rights, and each release publishes `SHA256SUMS` so you can verify your download
(`Get-FileHash Vigil-<version>.exe`). `Vigil-<version>.exe --self-check report.json` checks that
the file and the runtime inside it belong together, without starting anything.
See [docs/TRUST_AUDIT.md](docs/TRUST_AUDIT.md).

## Build

Requirements: Visual Studio 2022 Build Tools (x64), CMake ≥ 3.20, and a JDK for the JNI headers.

```powershell
cmake -S . -B build -A x64
cmake --build build --config Release
ctest --test-dir build -C Release           # the suites, format fixtures and offline instruments
build\Release\VigilPreview.exe              # UI + engine with a simulated arena
build\Release\VigilPreview.exe --shot out.png --page players --player Kestrel --tab evidence --theme 7
build\Release\VigilShadow.exe --trace tests\traces\golden-arena.vtrace   # a trace through the engine host, as Vigil.dll runs it
build\Release\Vigil.exe --self-check report.json   # verifies the exe and its embedded runtime; starts nothing
python tools\ci\launcher_parity.py --build build\Release --rust-dir build\cargo\launcher --scratch build\launcher-parity   # the Rust launcher against the C++ launcher and its frozen references
build\Release\VigilParity.exe parity.txt           # full engine state over the scenario corpus (compare two builds)
build\Release\VigilServices.exe --all --fixtures tests\fixtures\services --reference tests\fixtures\services-reference   # the Rust services as Vigil.dll runs them, against the C++ services' frozen results

# Rust (rust/; toolchain pinned in rust/rust-toolchain.toml)
cd rust; cargo fmt --check; cargo clippy --all-targets -- -D warnings; cargo test --release; cd ..
rust\target\release\replay-check.exe tests\traces\golden-arena.vtrace tests\traces\golden-arena.expect.json --strict --engine
python tools\ci\cross_formats.py --cpp build\Release\VigilFormats.exe --rust rust\target\release\vigil-fmt.exe --fixtures tests\fixtures --work build\round-trips
python tools\ci\toolkit_parity.py --rust rust\target\release\vigil-preview.exe --scenes tests\fixtures\ui\gallery --work build\toolkit-parity
python tools\ci\page_parity.py --preview build\Release\VigilPreview.exe --work build\page-parity   # the interface against the C++ interface's frozen references (also ui_workflows.py, ui_switch.py, ui_declarations.py)
```

`-DVIGIL_RUST_ENGINE=ON` (the default; needs cargo) builds the Rust engine, **Vigil's detection
engine** (RUST_PLAN P5; Status → Diagnostics "Engine", "Engine view"), and everything that runs it:
`Vigil.dll`, the preview, the tools and the engine host tests (`shadow_tests`, `host_tests`,
`VigilShadow`), and the Rust services, **Vigil's utilities and identity tools**
(RUST_PLAN P7A; Status → Diagnostics "Services"; `feature_tests`, `services_tests`, `VigilServices`),
and the Rust interface, **Vigil's only interface** (RUST_PLAN P7C; Status → Diagnostics "Interface";
the C++ interface was removed in P7C-1 — a failure restarts the interface once, a second one stops it
while detection continues). Since the P7D switch the runtime's chat alerts, briefing, highlight and
`/vigil <player>` read the Rust engine through queries (`VigilShadow --runtime`, CTest
`shadow_runtime`); since the P7D completion (RUST_PLAN P7, complete) there is no C++ copy of the
engine's state left — the C++ view and the C++ engine model were removed (C ABI 8).
It needs `rust/.cargo/config.toml` (the static CRT) and refuses to configure without it. Without it
only the toolkit fixtures build (the C++ engine was removed when P5 completed, the C++ services when
P7A completed, the C++ interface at P7C-1). `-DVIGIL_BUILD_RUST=ON` makes `cmake --build` build the
Rust tools and adds the Rust tests, the format round trips, engine parity (against the C++ engine's
frozen outputs, `tests/fixtures/engine-reference`), test parity and services parity (against the C++
services' frozen results, `tests/fixtures/services-reference`) to CTest, and the interface's
references (`tests/fixtures/ui-reference`, frozen from the C++ interface and toolkit before their
removal): the gallery (every scene × 9 themes × 2 scales through the Rust toolkit), the pages (every
view × 9 themes × 3 scales, key sequences, search queries, tolerance 0, with their probes), the
workflows, the settings declarations, and the interface's failure handling (the GL instruments
skipped without OpenGL framebuffer objects).

`build\Release\Vigil.exe` is the distributable (published as `Vigil-<version>.exe`); it embeds
`Vigil.dll`. Since RUST_PLAN P8 it is **the Rust launcher** (`rust/crates/vigil-launcher`, built by
CMake through cargo with the launcher's resources; CTest `launcher_parity` compares it with the C++
launcher and its frozen references, `tests/fixtures/launcher-reference`). The C++ launcher is still built
for this one release as `build\Release\VigilLauncherCpp.exe` — the reference and the fallback, not
published. The version comes from `version.yaml`. The Java shims (`src/game/bytecode/`) are
generated from `java/src` with `python tools/build_java.py`; brand assets with
`python tools/make_brand_assets.py`. CI and releases: [docs/RELEASE_PROCESS.md](docs/RELEASE_PROCESS.md).

## Layout

```
src/core/        logging, JSON, paths, typed settings registry                  (vigil_core)
src/detection/   the engine's configuration and its documents, the registry binding,
                 frame types, traces — the engine itself is Rust                 (vigil_detection)
src/utilities/   the utilities' settings and activity log (the utilities are Rust) (vigil_services)
src/identity/    the identity façade (a view of the Rust service); src/net/ HTTPS (vigil_services)
src/ui/          the C++ launcher's drawing toolkit (renderer, fonts, icons, themes, motion;
                 until the P8 completion)                                        (vigil_toolkit)
src/game/        Minecraft adapter over JNI: sampler, context, chat, utilities, alerts, highlight
src/platform/    DLL bootstrap, render/input hooks, runtime version guard; the C++ launcher
                 (VigilLauncherCpp.exe, kept for the P8 switch release)
src/shadow/      the engine host (the Rust engine, its configuration, the runtime's queries,
                 restart and stop), its C ABI header and wrapper; the services driver
                 (the Rust services, their clients and the identity view); the interface
                 driver (the Rust interface, its restart and stop), its host bridge and settings
tests/           the host code's, the engine host's and the services' suites (the engine's are
                 Rust), shared framework, simulator, scenario corpus and generators, golden trace, fixtures shared with
                 Rust, the C++ engine's, services' and interface's frozen outputs
                 (tests/fixtures/*-reference)
tools/           preview harness, parity probe, engine host offline, services harness, the C++
                 launcher's harness, format fixtures, CI checks, Java and brand asset builders
rust/            Cargo workspace: vigil-formats (every file format, byte-compatible),
                 vigil-detection (the engine — ported from C++ and proven identical to it — with
                 marks, profiles, history, journal, log channel; every C++ engine test mirrored by
                 name; replay-check, vigil-parity), vigil-services (utilities and identity tools,
                 driving Vigil since P7A), vigil-ui (the UI toolkit, pixel-identical to
                 the C++ toolkit, and the vigil-preview harness), vigil-app (the interface:
                 pages, HUD, shell, search, records; Vigil's only interface since P7C-1), vigil-ffi
                 (the C ABI: vigil_rs.lib, linked into Vigil.dll) and vigil-launcher (Vigil.exe
                 since P8, and its harness)
docs/            architecture, validation, release process, audits and reports
```

## Documentation

**Current:** [Plan](PLAN.md) · [Final report](docs/FINAL_REPORT.md) ·
[Architecture](docs/ARCHITECTURE.md) · [Validation](docs/VALIDATION.md) ·
[Live validation](docs/LIVE_VALIDATION.md) · [Release process](docs/RELEASE_PROCESS.md) ·
[Rust plan](RUST_PLAN.md) ([P1](P1_PLAN.md), [P2](P2_PLAN.md), [report](docs/RUST_P1_P2_REPORT.md);
[P3](P3_PLAN.md), [P3A](P3A_PLAN.md), [report](docs/RUST_P3A_REPORT.md);
[P3B](P3B_PLAN.md), [report](docs/RUST_P3B_REPORT.md);
[P4](P4_PLAN.md), [report](docs/RUST_P4_REPORT.md); [P5](P5_PLAN.md), [report](docs/RUST_P5_REPORT.md);
[P5 completion](P5_COMPLETION_PLAN.md), [report](docs/RUST_P5_COMPLETION_REPORT.md); [P6](P6_PLAN.md), [report](docs/RUST_P6_REPORT.md);
[P7](P7_PLAN.md), [P7A report](docs/RUST_P7A_REPORT.md);
[P7A completion](P7A_COMPLETION_PLAN.md), [report](docs/RUST_P7A_COMPLETION_REPORT.md);
[P7B](P7B_PLAN.md), [report](docs/RUST_P7B_REPORT.md);
[P7C](P7C_PLAN.md), [report](docs/RUST_P7C_REPORT.md);
[P7C completion](P7C_COMPLETION_PLAN.md), [report](docs/RUST_P7C_COMPLETION_REPORT.md);
[P7D](P7D_PLAN.md), [report](docs/RUST_P7D_REPORT.md);
[P7D completion](P7D_COMPLETION_PLAN.md), [report](docs/RUST_P7D_COMPLETION_REPORT.md);
[P8](P8_PLAN.md), [report](docs/RUST_P8_REPORT.md)) ·
[Tech debt](docs/TECH_DEBT.md)

**Design and earlier passes:** [Quality report](docs/QUALITY_REPORT.md) ·
[Polish report](docs/POLISH_REPORT.md) · [Trust audit](docs/TRUST_AUDIT.md) ·
[Detection framework](docs/DETECTION_FRAMEWORK.md) · [Detection redesign](docs/DETECTION_REDESIGN.md) ·
[UI/UX](docs/UI_UX.md) · [Brand](docs/BRAND.md) · [Plans](docs/history/) ·
[2.0 implementation summary](docs/IMPLEMENTATION_SUMMARY.md)

Inter typeface © The Inter Project Authors, SIL Open Font License 1.1 (`assets/fonts/LICENSE-Inter.txt`).
