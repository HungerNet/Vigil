# UI / UX

![Overview](images/overview.png)

## Architecture

The interface is drawn natively with OpenGL inside Minecraft's frame (SwapBuffers hook), not
with Minecraft's GUI system. In Minecraft 1.21.11 and later Vigil draws into a picture that the game shows ([DESIGN.md](DESIGN.md), "Drawing"). When the menu opens, Vigil displays its embedded `VigilMenuScreen`
subclass so the game releases the mouse and stops player input; window input is routed to the UI
through the window-procedure hook.

| Layer | Where (`rust/crates`) | Notes |
|---|---|---|
| Renderer | `vigil-ui/src/gfx.rs` | Anti-aliased rounded rects, gradients, soft shadows, rings, arcs, strokes, polygons; clip/alpha/offset stacks; frosted backdrop blur; full GL state save/restore |
| Typography | `vigil-ui/src/font.rs` | Embedded Inter (Regular, Medium, SemiBold, Display SemiBold) rasterized through GDI glyph outlines at exact pixel sizes; kerning; ellipsis and wrapping. A text that had to be shortened is shown in full in a tooltip, under the mouse or with the keyboard's focus; `font.rs` notes it, so no page can forget it. `tools/ci/ui_cuts.py` lists such texts |
| Icons & mark | `vigil-ui/src/icons.rs` | Original stroke icons on a 20-unit grid; the Vigil mark |
| Motion | `vigil-ui/src/anim.rs` | Springs with sub-stepping, curated easing curves, Full/Reduced/Off |
| Themes | `vigil-ui/src/theme.rs` | Nine themes, accent choices, and one theme of the user's own, which a line of text can hold (`vigil-theme …`) |
| No bands | `vigil-ui/src/dither.rs` | The window's background passes through few steps of brightness, each a visible stripe. Its pixels are mixed from two neighbouring steps instead, and a faint grain hides the steps of the blur |
| Sounds | `vigil-ui/src/sound.rs` | Made by calculation, in eleven packs, one for touches and one for alerts, each with its volume; off until the user wants them. Two more packs, Minecraft and Note Block, have the game play its own sounds. What happened out of view is never cut off by a click. On Windows `sys/wave.rs` plays them and writes into `vigil.log` how that went |
| Widgets | `vigil-ui/src/widgets` | Immediate-mode controls with retained animation state; setting rows generated from the registry |
| Shell & pages | `vigil-app/src/app.rs`, `pages` | Navigation rail, transitions, toasts, nine pages |

Layout is in density-independent units; the scale follows the window height and the user's
*Interface scale* setting (from half to twice the size, but never so large that the window does not hold it).

## Information architecture

| Page | Purpose |
|---|---|
| **Overview** | One question: who is worth a look? One list (most suspicious or latest first), each player with the reason and what is left to do ("Decide", or the mark you set); above it how many are in this game, to decide, and decided |
| **Players** | Everyone seen, and a profile each: Summary (confidence over the session, what drives it, the strongest evidence in plain words), Evidence (timeline, observations, the reasoning behind each, and a replay of the seconds around it), Behavior, Identity |
| **Records** | Marked players, saved profiles, exports, and imports |
| **Matches** | Past matches, each with **Watch in Minecraft** if its replay was saved: the server, the length, who was flagged, whom you confirmed or reported, and the evidence as it was; and for each server how often somebody is flagged |
| **Replays** | Every replay that is kept: in two tabs. Matches: those that the game itself plays again, to rename and to keep. Clips: the seconds around evidence, of this session, of past matches, and of saved profiles. The list on the left, the replay on the right |
| **Checks** | One sensitivity for all checks (it asks before it replaces values of the user's own), whether those in beta alert, and the checks by category, each with a switch; how it works, its sensitivity, its indicators, the advanced settings on demand |
| **Utilities** | Two tabs. Every server: Auto GLHF, Auto GG, the report reminder, the skin denicker. Hypixel: Auto Who, Fast Buy (1.8.9 only), the party detectors, the number denicker. What is off shows only what it does |
| **Settings** | Tabs under headings, and a field that finds a setting in all of them. Detection: General, Servers, Players. Alerts: Alerts, Suspect Highlight, Sounds. Menu: Appearance, Accessibility, Keybinds. Data: Recordings, Data. More: Discord, Updates, Advanced (everything a player need not know, with one button that resets it), About |
| **Status** | Whether Vigil runs correctly, and what is wrong if it does not. Part by part under "Details" |
| **Help** | Something is wrong, or a cheater was missed: what is needed goes into one file and an email is begun |

## The first start

Four steps, about a minute, skippable at every step, and repeatable from Settings → About or the search
(`vigil-app/src/onboarding.rs`):

1. **Vigil is running**: in which game, with how many checks, and the key that opens it.
2. **Try an alert**: the window fades away, a sample alert appears where real ones do, and the menu key opens it. It is drawn by the
   code that draws real alerts and marked as a sample; the engine knows nothing of it.
3. **Your choices**: which alerts, where, how sensitive, which theme. They apply at once.
4. **Extras**: the helpers, whether Discord shows Vigil, and what goes online.

After that each page shows one sentence at its bottom the first time it is opened (`ui.hintsSeen` remembers which were seen).
Who finished the introduction before it had the switch for Discord is offered it in a strip above every page (`vigil-app/src/discord_offer.rs`): **Turn on**,
**Choose what** (its settings) or **No thanks**. Any answer ends it for good, as does switching it on elsewhere, or a tour that was finished or skipped
(`ui.discordSeen`).
The menu key also closes the menu, unless a text field has the keyboard.

## Text

* Descriptions wrap; none is cut off at the size most people use. Cut text is a layout error, not a way to save space.
* Plain words before figures: `vigil-app/src/plain.rs` has one sentence for every kind of evidence ("Is not pushed back when hit"), and
  a test that none is missing. The measurement stands below it, the reasoning one click away.

## Finding things

- Category → module → settings drill-down with inline toggles in the list.
- Search over check names and summaries.
- Presets before knobs; a check's advanced settings behind a disclosure, all others in one section of Settings.
- Keyboard: `Ctrl+1…8` switches pages, `Esc` closes popups, then fields, then the menu.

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
| Tooltips | 350 ms intent delay, fade, and 4 dp rise |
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
blur, severity scale, and chart palette. Accents override the signature color and are darkened
automatically on light surfaces to keep contrast.

## In game

- **Alerts** on the screen, three at most. Compact (the default): who, which check, and why, in two lines; one line below them names
  the key and the player it opens. Detailed: the confidence of the last minute as well. The corner and the time are settings,
  and "Move the overlay" (Settings → Alerts, `vigil-app/src/overlay_editor.rs`) puts them, and the cards about a match, anywhere. A place is a share of the free room, so it fits every size of the window.
- **Chat alert**: `[Vigil] Name · Check 82%`; hover shows the evidence; click reports the player (or
  opens them in Vigil when *Click to report* is off). A report is the server's command: `/wdr <player>` on Hypixel, `/report <player>` elsewhere, or what
  the server's profile says; one with `<reason>` in it asks for the reason first.
- **After a match** (Settings → Alerts and Utilities, off until turned on): a card with its length, who was flagged, and whom you reported; and in chat, a line to
  click for each player you confirmed but have not reported.
- **Suspect Highlight**: outlines players above the threshold in world space, colored from
  amber to red by suspicion, with an optional faint tinted volume.

## Replays and cards

- **Replay** (`vigil-app/src/pages/replay.rs`): the seconds around a piece of evidence, as a top view, a side view, or in 3D (`replay/space.rs`: simple figures on the ground somebody stood on, a camera that flies freely, follows the suspect, or sees through the eyes of either): where the suspect and the target
  stood and looked, their way, and each hit with its distance. Play, step by single ticks, slower. One click opens it: "Replay" at a player on the
  Overview (their latest evidence), the play symbol at the strongest evidence of a profile's Summary, "Watch the latest replay" in the search, and "Watch replay" at each
  observation. The buttons say "Replay", because "watch" alone means the watchlist. The engine keeps them (`vigil-detection/src/engine/clips.rs`) from what the checks read
  anyway, in 12 MB of memory at most for all players together; no check reads them. A saved or exported profile holds them, too.
- **Evidence card** (`vigil-app/src/evidence_card.rs`): one click draws a picture of 1280×720 in the user's theme, with the player's name, Vigil's confidence, the strongest evidence, a still of the replay
  and the date. It is saved to `cards`, and on Windows copied as well, to be pasted.

## Verification

`vigil-app-preview` (`rust/crates/vigil-runtime/src/bin`) renders the real interface and engine against a simulated
arena and writes PNG screenshots (`vigil-app-preview --shot out.png --page players --theme 3`); without `--shot` it
opens a window to use the interface in. `tools/ci/page_parity.py` compares every page with
its recorded picture.

## Brand

<img src="../assets/brand/vigil-app-icon.png" width="128" alt="Vigil app icon">

### Idea

A *vigil* is a period of staying awake to keep watch. Vigil keeps watch so the player does not
have to, and it reports only what it can explain.

**Keywords:** vigilance, observation, awareness, investigation, intelligence, precision,
confidence, trust.

**Positioning:** a premium software platform for detection and analysis, not a gaming client.

### Logo

A geometric **V**. The outer silhouette is strictly straight (precision); the inner notch is a
gentle bowl, the lower lid of an attentive eye, in which a single point of focus rests. The first
read is the V. The observation idea comes second and stays quiet: no literal eye, no shield,
sword or mascot. The point can be read as an iris, a pearl in its setting, or the candle of a
vigil.

| File | Use |
|---|---|
| `assets/brand/vigil-mark.svg` | Mark in ink with the iris focus point |
| `assets/brand/vigil-mark-mono.svg` | Single color (`currentColor`), for embossing, favicons, monochrome contexts |
| `assets/brand/vigil-lockup.svg` | Mark + VIGIL wordmark |
| `assets/brand/vigil-app-icon.svg` / `.png` | Application, splash, and social profile icon |
| `assets/brand/vigil.ico` | Launcher icon (16–256 px) |

All of these are generated by `tools/make_brand_assets.py` from the same geometry the UI uses
(`rust/crates/vigil-ui/src/icons.rs`). At 32 px and below the mark is scaled up within the tile for legibility.

**Construction** (unit square):

1. Outer V: top corners A (0.04, 0.10) and B (0.96, 0.10), apex (0.5, 0.94).
2. Arms have a constant width of 0.20 measured perpendicular to the outer edge, so the inner
   edges run parallel to the outer ones.
3. The focus point sits at (0.5, 0.31), radius 0.064. The notch is an arc **concentric with the
   focus point** and tangent to both inner edges (radius ≈ 0.103): the lid literally cradles the
   light, leaving an even gap around it.
4. Optical finish: outer top corners rounded by 0.022, apex by 0.03 — invisible at 16 px, felt at
   app-icon size.

The SVGs use true arcs (`A` commands) for the fillets and the lid, generated from the same
construction as the renderer.

**Clear space:** half the mark's height on every side. **Minimum size:** 16 px (the focus point
may merge with the bowl at that size; the V must remain).

### Wordmark

VIGIL in Inter SemiBold, uppercase, tracked +0.2 em. Always paired with the mark at a height of
about 45% of the mark.

### Color

| Token | Hex | Use |
|---|---|---|
| Midnight ink | `#0E1117` → `#131722` | Primary surfaces |
| Ink text | `#E8ECF3` | Mark body, primary text on dark |
| Iris | `#8FA8FF` | Brand accent, focus point, selection |
| Vigil gold | `#E2B866` | Secondary warmth (Vesper theme, special moments) |
| Clear | `#5CC8B2` | Severity: nothing notable |
| Notice | `#E8B35A` | Severity: rising |
| Alert | `#F0766A` | Severity: high |
| Critical | `#E5484D` | Severity: detection |

Color carries meaning: surfaces stay quiet, and the severity scale is reserved for confidence.

### Typography

Inter (SIL OFL 1.1) for everything; Inter Display for headings and metrics; a system monospace
for raw values. Scale: 10.5 overline (tracked caps) · 11 · 12 · 13 · 14 · 16 · 24 · 28 · 32.

### Voice

Precise, calm, evidential. Vigil reports observations and never accuses.

- ✓ "Hit Fennick from 3.91 blocks."
- ✓ "Jump landed after 8 ticks on flat ground."
- ✗ "HACKER DETECTED!!"

Chat signature: `§8[§9Vigil§8]`.
