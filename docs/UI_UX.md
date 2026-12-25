# UI / UX

> **Note (P8 completion):** this design record names the C++ files of its time. The interface and the
> toolkit are Rust now — `rust/crates/vigil-app` and `rust/crates/vigil-ui`; `src/ui` was removed (its
> interface in RUST_PLAN P7C-1, its drawing core with the C++ launcher at the P8 completion). The preview is
> `vigil-app-preview` since the P9 completion.

> **Update (1.0-dev.7):** the navigation was regrouped (Monitor · Investigate · Configure + Status), Evidence and Players merged into one profile, and the motion system was centralised in `src/ui/motion.h`. See [`PLAN.md`](../PLAN.md) §3–5 and [`POLISH_REPORT.md`](POLISH_REPORT.md) §4–5.

![Overview](images/overview.png)

## Architecture

The interface is drawn natively with OpenGL inside Minecraft's frame (SwapBuffers hook), not
with Minecraft's GUI system. When the menu opens, Vigil displays its embedded `VigilMenuScreen`
subclass so the game releases the mouse and stops player input; window input is routed to the UI
through the window-procedure hook.

| Layer | File | Notes |
|---|---|---|
| Renderer | `src/ui/gfx.*` | Anti-aliased rounded rects, gradients, soft shadows, rings, arcs, strokes, polygons; clip/alpha/offset stacks; frosted backdrop blur; full GL state save/restore |
| Typography | `src/ui/font.*` | Embedded Inter (Regular, Medium, SemiBold, Display SemiBold) rasterized through GDI glyph outlines at exact pixel sizes; kerning; ellipsis and wrapping. A text that had to be shortened is shown in full in a tooltip, under the mouse or with the keyboard's focus; `font.rs` notes it, so no page can forget it. `tools/ci/ui_cuts.py` lists such texts |
| Icons & mark | `src/ui/icons.*` | 45 original stroke icons on a 20-unit grid; the Vigil mark |
| Motion | `src/ui/anim.h` | Springs with sub-stepping, curated easing curves, Full/Reduced/Off |
| Themes | `src/ui/theme.*` | Five complete themes + accent choices |
| Widgets | `src/ui/widgets.*` | Immediate-mode controls with retained animation state; setting rows generated from the registry |
| Shell & pages | `src/ui/app.cpp`, `page_*.cpp` | Navigation rail, transitions, toasts, five pages |

Layout is in density-independent units; the scale follows the window height and the user's
*Interface scale* setting.

## Information architecture

| Page | Purpose |
|---|---|
| **Overview** | One question: who is worth a look? One list (most suspicious or latest first), each player with the reason and what is left to do ("Decide", or the mark you set); above it how many are in this game, to decide and decided |
| **Players** | Everyone seen, and a profile each: Summary (confidence over the session, what drives it, the strongest evidence in plain words), Evidence (timeline, observations, the reasoning behind each), Behavior, Identity |
| **Records** | Marked players, saved profiles, exports and imports |
| **Checks** | The checks by category, each with a switch; how it works, its sensitivity, its indicators, the advanced settings on demand |
| **Utilities** | Two tabs. Hypixel: Auto Who, Fast Buy, the party detectors, the number denicker. Every server: the skin denicker |
| **Settings** | General, Alerts, Keybinds, Suspect Highlight, Exemptions, Appearance, Accessibility, Data, Advanced (everything a player need not know, with one button that resets it), About |
| **Status** | Whether Vigil runs correctly, part by part; the diagnostics report |

## The first start

Four steps, about a minute, skippable at every step and repeatable from Settings → About or the search
(`vigil-app/src/onboarding.rs`):

1. **Vigil is running**: in which game, with how many checks, and the key that opens it.
2. **Try an alert**: the window fades away, a sample alert appears where real ones do, and the menu key opens it. It is drawn by the
   code that draws real alerts and marked as a sample; the engine knows nothing of it.
3. **Your choices**: which alerts, where, how sensitive, which theme. They apply at once.
4. **Extras**: the helpers, and what goes online.

After that each page shows one sentence at its bottom the first time it is opened (`ui.hintsSeen` remembers which were seen).
The menu key also closes the menu, unless a text field has the keyboard.

## Text

* Descriptions wrap; none is cut off at the size most people use. Cut text is a layout error, not a way to save space.
* Plain words before figures: `vigil-app/src/plain.rs` has one sentence for every kind of evidence ("Is not pushed back when hit"), and
  a test that none is missing. The measurement stands below it, the reasoning one click away.

## Workflow lessons (Vape V4, Prestige) — adapted, not copied

- Category → module → settings drill-down with inline toggles in the list.
- Search over check names and summaries.
- Presets before knobs; a check's advanced settings behind a disclosure, all others in one section of Settings.
- Keyboard: `Ctrl+1…5` switches pages, `Esc` closes popups, then fields, then the menu.

## Education

- Every setting row shows the label, a one-line description, and an info icon whose tooltip
  explains what the setting does. Tooltips never contain recommended values.
- Defaults appear separately: a tick mark on slider tracks and the reset button's tooltip
  ("Reset to default · 3.30 blocks"). Modified settings get an accent dot.
- Quality-reducing states show an inline warning (e.g. sampling on, an indicator off, latency
  compensation below 3 ticks, analyzing lobbies).
- Each check has a "how it works" paragraph; each piece of evidence carries its own reasoning.

## Motion signatures

| Interaction | Motion |
|---|---|
| Open | Backdrop blur and tint fade in; window rises 22 dp with an emphasized decelerate (0.42 s) |
| Close | Reverse with a quick out-cubic (0.22 s) |
| Navigation | Nav indicator glides on a spring; page content fades and rises 10 dp |
| Toggle | Knob travels on an under-damped spring and stretches while pressed |
| Slider | Knob grows on hover/drag with a soft glow; value bubble springs |
| Segmented control | Selection pill glides between options |
| Feed items | Slide in from the left and fade as they arrive |
| Confidence rings, metrics | Values ease toward targets (count-up) |
| Tooltips | 350 ms intent delay, fade and 4 dp rise |
| Toasts | Slide in from the right on a spring, restack smoothly, drain a time hairline |
| Detections | Badge pulse on the Evidence nav item |

*Reduced* motion keeps state changes (stiffer, no overshoot, no travel); *Off* is instant.

## Themes

| Theme | Character |
|---|---|
| Midnight (default) | Ink graphite, iris accent, soft shadows, frosted backdrop |
| Vesper | Warm espresso surfaces, candle-gold accent |
| Obsidian | True black, hairline borders, no shadows, mint accent, stronger tint |
| Glacier | Light workspace, cool paper tones, deep-iris accent, lighter shadows |
| Aurora | Blue-violet depth, cyan signal, stronger accent glow |

Each theme defines surfaces, borders, highlights, radii, shadow strength, glow, backdrop tint and
blur, severity scale and chart palette. Accents override the signature color and are darkened
automatically on light surfaces to keep contrast.

## In game

- **Alerts** on the screen, three at most. Compact (the default): who, which check, and why, in two lines; one line below them names
  the key and the player it opens. Detailed: the confidence of the last minute as well. The corner and the time are settings.
- **Chat alert**: `[Vigil] Name · Check 82%`; hover shows the evidence; click runs `/wdr` (or
  opens the player in Vigil when *Click to report* is off).
- **Suspect Highlight**: outlines players above the threshold in world space, colored from
  amber to red by suspicion, with an optional faint tinted volume.

## Verification

`vigil-app-preview` (`rust/crates/vigil-runtime/src/bin`) renders the real interface and engine against a simulated
arena and writes PNG screenshots (`vigil-app-preview --shot out.png --page players --theme 3`); without `--shot` it
opens a window to use the interface in. All pages and all five
themes were rendered and reviewed; layout defects found this way (indicator columns, truncated
sensitivity text, header width) were fixed.
