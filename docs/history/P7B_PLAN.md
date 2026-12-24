# P7B — The UI toolkit and the Rust preview harness (plan)

Subphase P7B of [RUST_PLAN.md](RUST_PLAN.md) §7 (P7 split: [P7_PLAN.md](P7_PLAN.md) §2.3). Written
before any code of this subphase, after an audit of P7A (§1) and of the toolkit (§2), as RUST_PLAN
§11.2 requires. Implemented only once the P7A completion is finished. **P7C is not part of this
pass, and nothing in `Vigil.dll` changes.**

| | |
|---|---|
| **Scope (P7_PLAN §2.3)** | "The render backend (GL 1.x, the GDI glyph atlas), themes, icons, motion, sounds, widgets with focus and numeric entry; the Rust preview harness rendering a toolkit gallery and the preview's fixed scenes; `ui_logic` tests ported" |
| **Exit criteria (P7_PLAN §2.3, RUST_PLAN §7)** | "Gallery and primitive screenshots × 3 themes × 2 scales within tolerance of the C++ toolkit's; `ui_logic` mirrored by name (test parity matrix); no switch (nothing in the DLL changes)" |
| **Constraints** | Behavior-preserving (§11.3): the Rust toolkit draws what the C++ toolkit draws — the same GL calls with the same values — so no threshold, color, metric or layout changes. Nothing in `Vigil.dll` or the C ABI changes (the toolkit is not linked into the DLL until P7C). The C++ toolkit is not removed (it draws every page until P7C). Unsafe code is confined to one module of the new crate (the Win32/GL/GDI bindings) |
| **Baseline** | The tree after the P7A completion (built and gated in the same pass) |
| **Status** | **Implemented and validated** — [docs/history/RUST_P7B_REPORT.md](RUST_P7B_REPORT.md) records the results and every deviation from this plan (§7 of the report) |

---

## 1. Audit of P7A

P7A is complete when its completion report's criteria hold ([P7A_COMPLETION_PLAN.md](P7A_COMPLETION_PLAN.md)
§7, [docs/history/RUST_P7A_COMPLETION_REPORT.md](RUST_P7A_COMPLETION_REPORT.md)). P7B does not depend
on the services, so the audit asks only what P7B could disturb or rely on:

| # | Finding | Consequence |
|---|---|---|
| A1 | The services and the engine are reached by the UI through C++ views (`identity::Service::instance()`, the engine model). P7B's toolkit draws; it reads neither | Nothing of P7A is touched; the services' instruments stay green by construction (re-run in the gates) |
| A2 | The preview harness (`tools/preview`) renders pages with the C++ toolkit and is the screenshot instrument of every pass | It gains a `--gallery` mode (the toolkit alone) and keeps everything else; its page screenshots before/after this pass must be identical outside clock-driven regions |
| A3 | L24 was not reported; L25 is the next live item | P7B adds no live item (no DLL change) |

## 2. Audit of the toolkit

### 2.1 What it is

| Part | File | Lines | What it does | Platform surface |
|---|---|---|---|---|
| Render backend | `gfx.*` | 822 | `Renderer`: an immediate-mode 2D renderer on fixed-function OpenGL 1.x — dp → device pixels, anti-aliased shapes by 1 px feathered strips (rounded rects, gradients, strokes, shadows of 7 rings, circles, arcs, lines, ear-clipped polygons, area fills, diamonds), textured quads and discs, glyph quads, a 3-level backdrop blur by texture copies; clip/alpha/offset stacks; every GL state saved and restored around a frame; GL extension entry points | 169 `gl*` calls, `wglGetProcAddress` |
| Typography | `font.*` | 432 | Embedded Inter (4 faces, RCDATA) registered with `AddFontMemResourceEx`; glyphs rasterized by `GetGlyphOutlineW(GGO_GRAY8_BITMAP)` into 1024² alpha atlases per (face, pixel size) with a 0.85 gamma lift; kerning pairs; whole-pixel pens, tabular digits; width, wrap, ellipsis; atlas eviction | 13 GDI calls |
| Themes | `theme.*` | 518 | 9 built-in themes, accent choices, the Custom theme (HSV), higher contrast, severity ramp, crossfade transitions | — |
| Icons | `icons.*` | 531 | 90 vector icons on a 20-unit grid; the Vigil mark | — |
| Motion | `anim.h`, `motion.h` | 138 | Easing curves, exponential approach, sub-stepped springs; the motion language's constants | — |
| Sounds | `sound.*` | 155 | Five synthesized WAV tones; playback by `PlaySound` | `winmm` |
| Widgets | `widgets.*` | 1 228 | `Ui` (input, hot/active, springs and values, tooltips, overlays, keyboard focus order and ring, numeric entry); drawing helpers (card, chip, keycap, status dot, confidence ring, meter, empty state, formatters); controls (button, icon button, toggle, slider, segmented, tabs, dropdown, text field, key binding, info icon, number box); scrolling; setting rows | clipboard (`copyToClipboard`) |
| **Total** | | **≈ 3 800** | | |

The settings registry is reached by three widget functions only — `settingRow`, `settingRowHeight`,
`keyConflict` (and `formatSettingValue`) — which draw a *registry* setting; P7_PLAN §2.3 leaves the
registry boundary to P7C's audit.

### 2.2 What makes pixel parity reachable

The C++ toolkit's output is a pure function of its GL calls, and its GL calls are a pure function of
its inputs (layout, theme, text, input state, time) — no randomness, no threads. A port that issues
**the same GL calls with the same values in the same order** draws the same pixels on the same
driver. The values come from `float` arithmetic (identical in Rust when the operation order is
identical; RUST_PLAN §8), from CRT `float` functions (`cosf`, `sinf`, `powf`, `expf`, `fmodf`,
`roundf`, `lroundf` — `powf` was proven bit-exact in P3A; the rest are measured in this pass, §4 V2),
and from GDI (the same calls on the same fonts give the same glyph bitmaps and metrics). The proof is
therefore **exact**: zero differing pixels is the target; "within tolerance" in the exit criterion is
met with tolerance 0 or every difference is explained (§7).

### 2.3 Decisions

| # | Question | Decision |
|---|---|---|
| D1 | One crate or several | One new crate, **`vigil-ui`**: `sys` (the Win32, WGL, GL 1.x, GDI and winmm bindings — the only module with `unsafe`, as `abi.rs` is in `vigil-ffi`), `gfx`, `font`, `theme`, `anim` (with the motion language), `icons`, `sound`, `widgets`, `gallery` (§3.2), `png`; binary `vigil-preview` |
| D2 | Bindings | Hand-written `extern "system"` declarations (no dependency: the workspace has none, and adding `windows`/`gl` crates would bring a dependency policy decision for a few dozen functions) |
| D3 | What the gallery is | Not a second set of drawing code per language, but **one scene language** — like the services script: a scene file lists frames, input and toolkit calls (`roundRect`, `text`, `icon`, `button`, `slider`, `scroll` …). Both harnesses interpret it, so a scene is written once and drives both toolkits identically (§3.2). The scenes cover every primitive, every face and style, every icon, every theme color and every control in its states (rest, hover, pressed, focused, disabled, open, editing), over enough frames for springs to move |
| D4 | The C++ side | `VigilPreview --gallery <scene>` interprets the same scenes with the C++ toolkit; the rest of the preview is unchanged |
| D5 | Registry-bound widgets | `settingRow`, `settingRowHeight`, `keyConflict`, `formatSettingValue` stay C++ and move with the pages (P7C), when the registry boundary is decided. `copyToClipboard` too (only pages use it). Everything else of `widgets.*` is ported |
| D6 | Comparison | Raw RGBA from both harnesses (`--raw`), compared byte for byte by `tools/ci/toolkit_parity.py`; PNGs for review |
| D7 | Scales and themes | Exceeding the criterion: **all 9 built-in themes** (not 3) × **2 scales** (1.0 and 1.5 — a non-integer device-pixel ratio exercises every rounding path) × every scene |
| D8 | `ui_logic` | Its five tests mirrored by name in `vigil-ui/tests/ui_logic.rs` (in the test parity matrix); "uncertain finding language" tests `suspicion.*` over the engine model (P7C scope): listed as host-only until P7C |
| D9 | CI | The toolkit parity needs OpenGL with framebuffer objects; hosted runners have only GDI's software GL 1.1. It runs in CTest when a context with FBOs exists and is skipped (CTest skip code) otherwise; CI's UI smoke job (informational) runs it too. The Rust tests that need no GL (themes, motion, sounds, focus order, numeric entry, the scene parser, PNG) run everywhere |

## 3. Design

### 3.1 The crate

Modules mirror the C++ files and keep their names and order of operations (expression for
expression, as P3A did for the engine): `gfx.rs` (`Color`, `Rect`, `Point`, `Renderer`, `glx`),
`font.rs` (`Fonts`, `TextStyle`, the type scale, `next_codepoint`), `theme.rs`, `anim.rs` (`ease`,
`approach`, `Spring`, `motion`), `icons.rs`, `sound.rs`, `widgets.rs` (`Ui`, `InputState`, helpers,
controls, scrolling, `parse_number_input`, `next_focus_index`). The fonts are the same files
(`include_bytes!` of `assets/fonts/*.ttf`, registered from memory as the C++ code registers its
RCDATA resources). Global state the C++ toolkit keeps in statics (the active theme, the motion level,
the sound switch) is a `Theme`/`Motion` context held by `Ui`, with the same transitions.

### 3.2 The gallery: one scene language, two interpreters

A scene (`tests/fixtures/ui/gallery/<name>.scene`) is text, one call per line:

```
size 900 640            # the window in dp-independent pixels (the harness multiplies by --scale)
frames 24               # frames to run; the last is captured (and any frame named by `capture`)
frame 0                 # calls until the next `frame` run on every frame from this one on
mouse 120 80            # input for this frame (mouse, down, up, wheel, key, char, tab, shift-tab)
card 20 20 400 200
text Title 40 36 left 0 text "Rounded rectangles"
roundRect 40 70 120 60 14 accent
button b1 40 160 140 32 Primary "Save" icon Save
slider s1 200 160 220 32 0.42 0 1 0.05 0.5
```

Colors are theme roles (`text`, `accent`, `sevAlert`, `chart3` …) or `#rrggbbaa`; ids are hashed
with `hashId`. Each control keeps its value across frames (the interpreter holds it, as a page
would). Both interpreters are thin dispatch tables over the toolkit's public functions; a scene
cannot do anything the toolkit cannot. Scenes: `primitives`, `text`, `icons`, `themes`, `controls`,
`interaction` (hover, press, drag, wheel, Tab/Shift+Tab focus, Enter, typed numbers incl. an invalid
one, an open dropdown, a tooltip), `scroll`, `motion` (springs captured mid-flight at several frames),
`backdrop`.

### 3.3 The Rust preview harness (`vigil-preview`)

A hidden window with a WGL context (the C++ preview's pixel format), an FBO of the scene's size × scale,
the scene interpreted for its frames at 1/60 s each from a fixed start time, `glReadPixels` of the
captured frames, `--png` and `--raw` outputs (the PNG writer is the C++ preview's, stored deflate).
Options: `--gallery <scene> --theme N --scale S --png out.png --raw out.rgba`. Without FBOs it
reports "no framebuffer objects" and exits 77.

## 4. Validation

| # | Requirement | Instrument | Pass |
|---|---|---|---|
| V1 | **Pixel parity** of the toolkit | `toolkit_parity.py`: every scene × 9 themes × 2 scales, rendered by `VigilPreview --gallery` (C++ toolkit) and `vigil-preview --gallery` (Rust toolkit): raw RGBA compared | 0 differing bytes (or each difference explained and within tolerance, §7) |
| V2 | The CRT `float` functions the toolkit uses | A fixture of `cosf`, `sinf`, `powf`, `expf`, `fmodf`, `roundf`, `lroundf`, `floorf`, `ceilf` on the toolkit's input ranges, written by `VigilFormats` (MSVC CRT), checked by `cargo test` | Bit-identical |
| V3 | `ui_logic` mirrored | `vigil-ui/tests/ui_logic.rs`, `test_parity.py` (suite `ui_logic`, crate `vigil-ui`) | Four tests by name with the same expectation counts; one host-only (P7C) |
| V4 | Pure parts on every machine | `cargo test -p vigil-ui`: themes (every built-in field = the C++ declaration, via a fixture written by `VigilFormats`), motion curves and springs, sounds (WAV bytes = the C++ `synthesizeSound` bytes, fixture), focus order, number parsing, the scene parser, PNG | Green |
| V5 | Nothing in the DLL changes | DLL built from this pass vs the P7A completion's: the same size, imports and marker; `vigil_rs.lib` unchanged (the new crate is not one of its dependencies) | Identical but for the build ID |
| V6 | The C++ preview unchanged | Page screenshots before/after (two-run noise mask) | No difference outside clock-driven regions |
| V7 | Robustness | Hostile scene files refused with a message (both interpreters), never a panic or crash | Green |
| V8 | Gates | Full CTest; `/W4 /WX`; `fmt`, `clippy -D warnings` (unsafe only in `sys`); `validate_repo`; `--self-check` | Green |
| V9 | Falsification | §5 | Each fault caught |

## 5. Falsification plan

| # | Fault (Rust side unless noted) | Expected to be caught by |
|---|---|---|
| F101 | `contour`: one segment fewer per corner | V1 (`primitives`) |
| F102 | The glyph gamma 0.85 → 0.86 | V1 (`text`) |
| F103 | A theme color (Glacier's `textMuted`) off by one step | V1 (`themes`), V4 |
| F104 | `Spring::step`: sub-step 1/240 → 1/200 s | V1 (`motion`) |
| F105 | `next_focus_index` does not wrap | V3, V1 (`interaction`) |
| F106 | `parse_number_input` drops the step snap | V3, V1 (`interaction`) |
| F107 | The backdrop's second pass uses 4 taps with offsets × 1.0 instead of × 0.5 | V1 (`backdrop`) |
| F108 | C++ interpreter: a scene call skipped (the comparison must fail, not pass vacuously) | V1 |
| F109 | A sound's decay constant | V4 (WAV fixture), V3 |

## 6. Inventory

| # | Work | Where |
|---|---|---|
| W1 | The crate: `sys`, `gfx`, `font`, `theme`, `anim`, `icons`, `sound`, `widgets`, `gallery`, `png`; `vigil-preview` | `rust/crates/vigil-ui` |
| W2 | The C++ scene interpreter and `--gallery`, `--raw` | `tools/preview` |
| W3 | Scenes | `tests/fixtures/ui/gallery` |
| W4 | Fixtures: CRT `float` table, themes, sounds | `VigilFormats`, `tests/fixtures/ui` |
| W5 | `ui_logic` twins; the test parity matrix | `vigil-ui/tests`, `tests/test-parity.json` |
| W6 | `toolkit_parity.py`; CMake (CTest `toolkit_parity`, skip without FBOs); CI | `tools/ci`, `CMakeLists.txt`, `validate.yml` |
| W7 | Docs: this plan, the report, RUST_PLAN (P7B), ARCHITECTURE, VALIDATION, TECH_DEBT, README, rust/README | — |

## 7. Exit criteria

| Criterion | Evidence |
|---|---|
| Gallery and primitive screenshots within tolerance of the C++ toolkit's, ≥ 3 themes × 2 scales | V1 (9 themes × 2 scales × every scene; target 0 differing bytes; any difference listed with its cause) |
| `ui_logic` mirrored by name in the test parity matrix | V3 |
| Nothing in the DLL changes | V5 |
| Behavior preserved, gates green, falsification recorded, docs updated | V2, V4, V6–V9, W7 |

When all hold, RUST_PLAN marks **P7B complete**; **P7C** (pages, HUD, shell; the UI switch) is next
and is not begun in this pass.
