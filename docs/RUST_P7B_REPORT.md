# Rust migration — P7B: the UI toolkit in Rust

Subphase P7B of [RUST_PLAN.md](../RUST_PLAN.md) §7 (the P7 split: [P7_PLAN.md](../P7_PLAN.md) §2.3).
Plan: [P7B_PLAN.md](../P7B_PLAN.md). Before it: the P7A completion
([RUST_P7A_COMPLETION_REPORT.md](RUST_P7A_COMPLETION_REPORT.md)). **P7C (pages, HUD, shell and the UI
switch) and P8 were not started.**

| | |
|---|---|
| Status | ✅ **P7B is complete.** Every exit criterion holds, the pixel criterion with tolerance **0** (§4, §8) |
| What changed for the user | **Nothing.** `Vigil.dll` is the P7A completion's byte for byte but for the build ID (V5); no page, setting, file or behavior changed. There is no live item |
| What was added | `rust/crates/vigil-ui` (6 806 lines, of which 756 bindings in `sys.rs`; 619 lines of tests): the toolkit — renderer, typography, themes, icons, motion, sounds, widgets — and the gallery's scene language; the `vigil-preview` harness; `VigilPreview --gallery` (`tools/preview/gallery.*`), the same scene language over the C++ toolkit; 10 gallery scenes; `VigilUiFixtures` and the UI fixtures (CRT math, themes, sounds, motion); `toolkit_parity.py`; 49 hostile scenes; the `ui_logic` twins; CTest `ui_fixtures`, `toolkit_parity`; CI |
| Evidence | §4: 10 scenes × 9 themes × 2 scales, 774 captures, 397 596 879 pixels — **0 differing bytes**; the CRT functions on 6 011 inputs, every theme, sound and motion curve bit-identical; `ui_logic` 56 = 56 expectations by name; 49 hostile scenes refused by both interpreters; 9 faults injected, each caught by the instruments the plan named (after three scenes were strengthened, §5); the final gate in §4.1 |

---

## 1. Audit

The audit is the plan's (§1 P7A, §2 the toolkit). Implementation corrected three of its statements:

| Plan said | Found | Consequence |
|---|---|---|
| "90 vector icons" (§2.1) | **78** (`enum class Icon`, the Rust `Icon::ALL`) | The `icons` scene draws all 78 at three sizes |
| Controls in their states "rest, hover, pressed, focused, **disabled**, open, editing" (D3) | The toolkit has **no disabled state** (no control takes one) | Nothing to cover; every other state is in `controls` and `interaction` |
| The scene sketch (§3.2: `frame N`, `roundRect`, `#rrggbbaa`, input lines) | The language as built: calls run on every frame, input is `at F <event>`, colors `rgb:rrggbb[aa]` (a `#` starts a comment) | Documented in `vigil-ui/src/gallery.rs`; the same table of signatures in both interpreters |

## 2. What was built

| Part | Where | What |
|---|---|---|
| The toolkit | `rust/crates/vigil-ui/src/{gfx,font,theme,icons,anim,sound,widgets}.rs` | `src/ui`'s toolkit expression for expression: the same GL 1.x calls, values and order (feathered strips, 7-ring shadows, arcs, ear-clipped polygons, textured quads and discs, the 3-level backdrop blur, clip/alpha/offset stacks, GL state saved and restored); glyphs by `GetGlyphOutlineW(GGO_GRAY8_BITMAP)` with the 0.85 gamma into per-size atlases, kerning, tabular digits, wrap and ellipsis; the 9 themes, accents, Custom, higher contrast, crossfades; 78 icons and the mark; easing, springs, the motion language; the five sounds; `Ui` with hot/active, springs, tooltips, overlays, keyboard focus and ring, numeric entry, every control, scrolling |
| C++ semantics | `cpp.rs` | `std::max`/`min`/`clamp` (they differ from Rust's on ±0 and NaN), `static_cast<int>` truncation, `std::lround`, UCRT `printf("%.*f")` through `vigil-detection`'s byte-exact `printf` |
| Bindings | `sys.rs` | Win32, WGL, OpenGL 1.x (and the FBO/shader extension entry points), GDI, winmm — the crate's only `unsafe` (denied elsewhere; every block with `SAFETY:`); 50 GL value functions are `safe fn` (no pointer arguments) |
| Scene language | `gallery.rs` ⇄ `tools/preview/gallery.cpp` | 52 calls with one signature table; `at F` events (mouse, press/release, right press, wheel, key with modifiers, char, Tab/Shift+Tab, theme, motion level); captures; controls keep their values across frames; numbers bounded (±100 000), polygons ≤ 256 points |
| Harnesses | `vigil-preview` (Rust), `VigilPreview --gallery … --raw` (C++) | A hidden window, WGL context, an FBO of the scene × scale, fixed time steps from a fixed start, `glReadPixels`; `--raw` and `--png`; exit 77 without FBOs |
| Scenes | `tests/fixtures/ui/gallery` | `primitives`, `text`, `icons`, `themes`, `controls`, `interaction` (hover, press, drag past the end, wheel, segment, typing with backspace and caret moves, a number committed with step snapping and reopened, an invalid number, a dropdown driven by keys, Tab focus and a forced wrap, key capture, a tooltip), `scroll` (wheel easing mid-flight, clamp, thumb drag, hover inside), `motion` (a crossfade mid-blend, springs mid-flight, reduced and no motion), `lowfps` (the same at 25 fps), `backdrop` (two blur passes under a modal) |
| Fixtures | `tools/ui_fixtures` (`VigilUiFixtures`), `tests/fixtures/ui/{crt,themes,sounds,motion}.txt` | Written by the C++ toolkit, checked by `vigil-ui/tests/fixtures.rs` and by CTest `ui_fixtures` (the committed files = what the build produces) |
| Instruments | `tools/ci/toolkit_parity.py`; `vigil-ui/tests/{fixtures,ui_logic,gallery}.rs`; `tests/fixtures/ui/hostile-scenes.txt`; `tests/test-parity.json` (suite `ui_logic`) | §4 |
| Build, CI | `CMakeLists.txt`, `.github/workflows/validate.yml` | `VigilUiFixtures` + CTest `ui_fixtures` (every test build); CTest `toolkit_parity` (`VIGIL_BUILD_RUST`, skip code 77); the UI smoke job runs the toolkit parity and reports it skipped on software GL; test parity includes `ui_logic` |

Not ported, as the plan decided (D5): `settingRow`, `settingRowHeight`, `keyConflict`,
`formatSettingValue` (they draw registry settings) and `copyToClipboard` — with the pages, in P7C.

## 3. How exact parity was reached

The first scene compared (`primitives`) was byte-identical once both interpreters drew it; the rest
needed only fixes to the *scene language*, never to the toolkit port's arithmetic:

| Difference found | Cause | Fix |
|---|---|---|
| A `shadow` line parsed differently | The two signature tables disagreed on its arguments | One signature (`ffffffCff`) in both tables |
| `#rrggbb` colors cut the line | `#` starts a comment | Colors are `rgb:rrggbb[aa]` in both interpreters |
| `\u` escapes | Not part of the language | Scenes use `\xHH` UTF-8 bytes |

What made exactness possible, as the plan predicted (§2.2): the same `float` expressions in the same
order (Rust's `f32` arithmetic is IEEE like MSVC's `/fp:precise`), the C++ standard library's
semantics where Rust's differ (`cpp.rs`), the same CRT math (both link the static UCRT; the CRT
fixture proves each function bit-identical on the toolkit's inputs), and the same GDI calls on the same
embedded fonts.

## 4. Validation results

| # | Requirement | Result |
|---|---|---|
| V1 | Pixel parity | **10 scenes × 9 themes × 2 scales = 180 cases, 774 captures, 397 596 879 pixels: 0 differing bytes** (raw RGBA; no tolerance). The criterion asked for 3 themes and "within tolerance" |
| V2 | CRT `float` functions | `crt.txt`: 6 011 inputs over `sinf`, `cosf`, `tanf`, `acosf`, `atan2f`, `powf` (incl. the glyph gamma on all 256 coverage levels and the easing powers), `expf`, `sqrtf`, `fmodf`, `floorf`, `ceilf`, `roundf`, `lroundf` and the `double` forms of the trigonometric, `exp`, `pow`, `fmod` and `sqrt`: **0 differ** |
| V3 | `ui_logic` mirrored | `typed slider values` 11, `keyboard focus order` 6, `interface sounds` 21, `higher contrast` 18 — equal by name and count; `uncertain finding language` (4) host-only until P7C; `test_parity.py` complete |
| V4 | Pure parts everywhere | `themes.txt` (9 built-ins field by field with the severity ramp, higher contrast, 54 blends, 24 Custom themes, 78 `hsv` values, accents), `sounds.txt` (5 sounds × 6 volumes), `motion.txt` (curves, 6 approach rates, 7 springs × 4 frame rates, tweens, × 3 motion levels): **regenerated identically in Rust**; the C++ side checked by `ui_fixtures`; every scene parses; the PNG writer round-trips |
| V5 | Nothing in the DLL changes | `Vigil.dll` against the P7A completion's gate build: **the same size (4 720 640 bytes), the same imports (276 lines of `dumpbin /imports`), "C ABI 4", static TLS 136 bytes, no TLS callback**. 1 285 bytes differ, every one classified: the build ID (in the version string and the UTF-16 version resource), the PE and debug-directory timestamps, and 1 269 bytes of MSVC's anonymous-namespace tags (`?A0x…` in RTTI names), which are derived from the source path — the two gate copies live in different directories. No code or data byte differs; `vigil-ui` is not a dependency of `vigil-ffi` |
| V6 | The C++ preview unchanged | `VigilPreview` page screenshots (10 views incl. Status → Diagnostics and the HUD) against the P7A completion's build, with a two-run noise mask: the residual differences are in the clock-driven regions only (the rail's pulse dot, the overview and status timers and sparklines, the HUD's timer band); **the baseline compared with itself the same way gives differences of the same size in the same regions** (e.g. HUD 3 268 px vs 2 398 px, status 377 vs 556, checks 156 vs 4) |
| V7 | Robustness | 49 hostile scenes (missing, extra and malformed arguments, numbers out of range or in other notations, bad colors, unterminated strings and escapes, unknown calls, icons, styles, kinds, events and modifiers, an oversized polygon, sizes, frames and captures out of range) refused by **both** interpreters with a message and nothing written; non-UTF-8 text refused by the Rust parser |
| V8 | Gates | §4.1 |
| V9 | Falsification | §5 |

### 4.1 The final gate

A fresh copy of the working tree, one configure (`-DVIGIL_WARNINGS_AS_ERRORS=ON -DVIGIL_BUILD_RUST=ON`),
the full build and CTest, then every other gate:

| Check | Result |
|---|---|
| Build | `/W4 /WX`: 0 warnings, 0 errors (161 s) |
| CTest | **17/17** (896 s): `ui_logic`, **`ui_fixtures`**, `detection`, `records`, `validation`, `format_fixtures`, `shadow`, `shadow_mode`, `features`, `services`, `services_mode`, `rust_tests`, `format_round_trips`, `engine_parity` (508 s), `test_parity` (now with `ui_logic`), `services_parity`, **`toolkit_parity`** (131 s) |
| Toolkit parity | 49 hostile scenes refused by both interpreters; **10 scenes, 180 cases, 774 captures, 397 596 879 pixels: 0 differences** |
| UI fixtures | `VigilUiFixtures check`: the 4 fixtures match the committed files |
| Suites | detection 30/137, features 7/52, records 11/78, validation 10/199, ui_logic 5/60, shadow 13/62, services 14/67 — 0 failed (unchanged) |
| Engine | `VigilParity` twice: identical (`BD8432B1…`, the P7A completion's digest); golden outcome reproduced |
| Services | driver pump avg 11.0–12.1 µs, p99 18.9–25.2 µs (budget 1 ms) |
| Self-check | ok |
| The DLL | V5 above |
| Rust | `cargo fmt --check` 0, `clippy --all-targets -D warnings` 0 (workspace, `vigil-ui` included); `unsafe` outside `sys.rs`: none (one match is the crate's doc comment saying so). After the gate's copy one test (`gallery.rs`) gained `lowfps` in its list of required scenes; `cargo fmt --check` and `cargo test -p vigil-ui` were re-run on the tree: green |
| `validate_repo` | metadata, golden, engine-globals ok; links ok on the tree (the gate's copy was taken before this report existed, so the copy lacked it) |

## 5. Falsification

Each fault planted in a sandbox copy, the instruments run, the fault reverted (Rust faults: the Rust
harness rebuilt and compared with the unmodified C++ harness on the named scene at scales 1 and 1.5,
and `cargo test -p vigil-ui`).

| # | Fault | Caught by |
|---|---|---|
| F101 | `contour`: one segment fewer per corner | V1 `primitives`: 3 013 / 2 748 pixels differ (scales 1 / 1.5) |
| F102 | Glyph gamma 0.85 → 0.86 | V1 `text`: 22 101 / 34 133 pixels |
| F103 | Glacier's `textMuted` one step off (`0x566073` → `0x566074`) | V1 `themes`: theme 3 only, 4 001 / 9 034 pixels (the other 8 themes identical, as they must be); V4 `themes.txt` |
| F104 | `Spring::step` sub-step 1/240 → 1/200 s | V4 `motion.txt`; V1 `lowfps` (8 of 10 captures differ, up to 936 pixels) — **not** V1 `motion` (below) |
| F105 | `next_focus_index` does not wrap | V3 (`wraps both ways`); V1 `interaction` (8 captures differ, up to 13 436 pixels) after the scene was strengthened (below) |
| F106 | `parse_number_input` drops the step snap | V3 (`snapped to the step`); V1 `interaction` (4 captures: the reopened number box) after the scene was strengthened |
| F107 | The backdrop's composite offsets × 1.0 instead of × 0.5 | V1 `backdrop`: 230 486 / 441 525 pixels |
| F108 | C++ interpreter: the `chip` call skipped | V1 `themes`: 5 052 / 11 280 pixels — the comparison fails rather than passing vacuously; restored: identical |
| F109 | A sound's decay constant (Notify 11 → 11.5) | V4 `sounds.txt`. V3 does not catch it (its expectations are bounds: peak, duration, silence at the ends, which a slightly different decay still meets) — recorded as such |

**Three gaps found and closed.** In the first round F104, F105 and F106 were caught only by V4/V3, not by
V1 as the plan predicted:

* F104 — at 60 frames per second `ceil((1/60) / (1/240)) = ceil((1/60) / (1/200)) = 4` sub-steps, so
  no 60 fps scene can tell the two apart. Added `lowfps` (the springs and a crossfade at 25 fps, where
  the sub-steps are 10 vs 8).
* F105 — the interaction scene's Tab sequence ended where it started and never wrapped. It now
  presses Shift+Tab 30 times and once more, so focus must wrap past the first control.
* F106 — the scene typed 0.55, already on the 0.005 step. It now types 0.5531 (snapped to 0.555) and
  reopens the box, which shows the committed value.

Re-run with the strengthened scenes, V1 catches all three. The full matrix was re-run after the
change (§4.1).

## 6. Findings of the implementation

| # | Finding | Disposition |
|---|---|---|
| G1 | The plan's audit counted 90 icons; there are 78 | Corrected here (§1) |
| G2 | The toolkit has no disabled control state, which the plan listed among the states to cover | Corrected here (§1); nothing to port |
| G3 | A 60 fps scene cannot distinguish a spring sub-step of 1/240 from 1/200 s | The `lowfps` scene (§5) |
| G4 | Before the bounds, a scene could ask for unbounded work (a 10 000-point polygon is cubic to ear-clip) or for numbers whose `int` casts are out of range — where MSVC (`0x80000000`) and Rust (saturation) would differ | Numbers ±100 000, polygons ≤ 256 points, in both interpreters; hostile scenes cover them |

No toolkit bug was found in either language: the C++ toolkit is unchanged.

## 7. Deviations from the plan

| Plan | Done | Why |
|---|---|---|
| Fixtures written by `VigilFormats` (V2, V4, W4) | Written by **`VigilUiFixtures`** (`tools/ui_fixtures`), CTest `ui_fixtures` | `VigilFormats` links only the engine; the fixtures need the C++ toolkit (`vigil_ui`). Same pattern: `generate` and `check` |
| Scenes `primitives`, `text`, `icons`, `themes`, `controls`, `interaction`, `scroll`, `motion`, `backdrop` | All nine, plus **`lowfps`** | §5 (F104) |
| `ui_logic`: "four tests by name with the same expectation counts" | As planned | — |
| V6 screenshots compared against a pre-pass build | Compared against the P7A completion's gate build (the baseline the plan names) | — |
| Four clippy lints allowed crate-wide in `vigil-ui` | Not in the plan | The port keeps C++ literals, parameter lists and index loops (TECH_DEBT) |

## 8. Exit criteria review

| Criterion | Evidence | Met |
|---|---|---|
| Gallery and primitive screenshots within tolerance of the C++ toolkit's, ≥ 3 themes × 2 scales | V1: every scene × **9** themes × 2 scales, **0** differing bytes | ✅ |
| `ui_logic` mirrored by name in the test parity matrix | V3 | ✅ |
| Nothing in the DLL changes | V5 | ✅ |
| Behavior preserved, gates green, falsification recorded, docs updated | V2, V4, V6–V9; RUST_PLAN (P7B ✅, §6.2, §10.10), ARCHITECTURE, VALIDATION §14, TECH_DEBT, README, rust/README | ✅ |

## 9. Notes for the user

* Nothing to test in game: the release that carries this pass changes nothing in `Vigil.dll`. L25
  (the P7A completion's live item) is still the next live item.
* The toolkit parity needs a GPU driver (OpenGL framebuffer objects). It runs in CTest on a developer
  machine (`-DVIGIL_BUILD_RUST=ON`) and in every pass's gate; on GitHub's runners (software OpenGL
  1.1) the UI smoke job reports it skipped.
* Until P7C a change to `src/ui`'s toolkit must be made in `vigil-ui` too; the gallery fails
  otherwise. A new toolkit feature gets a line in both scene interpreters.
* **P7C** (the pages, the HUD and the shell on `vigil-ui`, and the UI switch) is next and needs its
  own plan (RUST_PLAN §11.2).
