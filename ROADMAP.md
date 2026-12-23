# Vigil roadmap: after the Rust migration

What comes after [RUST_PLAN.md](RUST_PLAN.md) (P1 to P10), in which order and why. Written 2026-12-22, while 1.0-dev.36 is being
tried live (L33). Each step gets a plan of its own before its code.

## 1. Goals

1. A faster and simpler Vigil, now that nothing has to look like C++ any more.
2. A better first start, and a clearer interface.
3. Vanilla and Lunar Client, both fully.
4. Minecraft 1.8.9, 1.21.11, 26.1.2, 26.2, 26.3, 26.4 and 26.4.1, and new versions without a rebuild of everything.
5. Windows, Linux and macOS.
6. Vigil starts by itself with the game.
7. **One Vigil program**: one file per operating system, from one source, with every supported version and client in it. One file
   for all three systems does not exist: each has a program format of its own.

## 2. What the versions need

From Mojang's version files (read 2026-12-22):

| Minecraft | Released | Java | Names in the game | Window library | Draws with |
|---|---|---|---|---|---|
| 1.8.9 | 2015-12 | 8 | scrambled | LWJGL 2 | old OpenGL |
| 1.21.11 | 2025-12 | 21 | scrambled; Mojang publishes the list | GLFW | modern OpenGL |
| 26.1.2 | 2026-04 | 25 | plain | GLFW | modern OpenGL |
| 26.2 | 2026-06 | 25 | plain | GLFW | OpenGL; Vulkan as an option |
| 26.3 | 2026-09 | 25 | plain | SDL 3 | OpenGL; Vulkan as an option |
| 26.4, 26.4.1 | 2026-12 | 25 | plain | SDL 3 | **Vulkan**; OpenGL where Vulkan is missing |

What follows from it:

* **Drawing comes first.** `vigil-ui` draws with OpenGL 1.x (`glBegin`), which only 1.8.9 still accepts. Modern OpenGL refuses it,
  Vulkan is something else, and on macOS OpenGL is going away. Mojang intends to remove OpenGL once Vulkan has proven itself, without a date.
* **The names are easy from 26.1 on**: they are the same in Vanilla, Lunar Client, Fabric and NeoForge. 1.21.11 is the hardest:
  its names differ between Vanilla, Fabric and NeoForge. So it comes after the 26 versions, not before them.
* **The surface is small.** Vigil uses 30 classes, 67 fields and 106 methods of the game (`docs/reference/mcp-obfuscation-map.json`).
* The launcher and the runtime know a game window by the classes `LWJGL` and `GLFW…`; SDL's is a third one. Neither asks which
  version runs before Vigil is loaded.

## 3. Branches

| Branch | What | Rule |
|---|---|---|
| `master` | Releases | Only merges the user approved |
| `dev` | The current version | **Fixes only** until 1.0-dev.37 is released |
| `p10-close` | 1.0-dev.37 (saves when the game closes) | Gets every fix from `dev`; merges into `dev` after L33 |
| `next` | This roadmap | Made from `p10-close`; gets every fix the same day |
| `next-<step>` | One step at a time | Made from `next`, merged into it when green, then deleted |

* **Fixes only flow up**: `dev` → `p10-close` → `next`. Nothing flows down before a release, so the current version stays as it is
  being tested.
* **No moved or renamed files before 1.0-dev.37.** That is what makes merging hard. The reorganization (step 4) waits for it.
* Until then `next` leaves the files alone that a fix of the current version would touch: `vigil-runtime/src/game`, `vigil-platform`,
  `vigil-jni`, `vigil-detection`. Steps 1 to 3 work in `vigil-ui`, `vigil-app` and `vigil-launcher`.
* After 1.0-dev.37 `p10-close` is gone, and finished steps go from `next` into `dev` one by one, each a release of its own.

## 4. Steps

| # | Step | Needs | Can start |
|---|---|---|---|
| 1 | Drawing without old OpenGL | — | now |
| 2 | First start and interface | — | now |
| 3 | Start with the game, built into Vigil | — | now |
| 4 | Reorganization and clean-up | 1.0-dev.37 | after L33 |
| 5 | Game profiles; Vanilla 1.8.9 | 4 | after 4 |
| 6 | The new versions: 26.1.2, 26.2, 26.3, 26.4 and 26.4.1, then 1.21.11 | 1, 5 | after 5 |
| 7 | Linux, then macOS | 1, 5, one version of 6 | after 26.4 works on Windows |
| 8 | AutoStart mod | 3, 6 | last |

### Step 1: drawing

The interface produces lists of triangles, text and clip rectangles instead of calling OpenGL. Small back ends draw them.

* **Back ends**: old OpenGL (1.8.9), modern OpenGL, and one for Vulkan. The Vulkan one is decided by a trial, in this order: hand the
  triangles to the game's own renderer (one way for OpenGL, Vulkan and all three systems), else hook Vulkan's present call.
  A window of its own over the game is the last resort: it does not work over exclusive full screen or on Linux under Wayland,
  which the game prefers since 26.3.
* **A software back end for the tests**: hosted runners have no usable OpenGL, so today no page is compared there (TECH_DEBT).
* **Speed**: each shape is a call of its own today. A list is one call for many shapes, and an unchanged one can be reused.
* **Proof**: on 1.8.9 every frozen frame stays equal, pixel for pixel. `runtime_perf` gets faster, never slower.
* The world highlight moves later (step 6): boxes projected onto the screen need no renderer of their own.

### Step 2: first start and interface

What the pages show today (rendered at 1280 × 720):

* The introduction is five cards of text. It explains the arithmetic ("a share of the remaining headroom") and never shows an alert,
  where the player will meet Vigil most. It appears only when the menu is opened for the first time.
* Descriptions are cut off with "…" on most pages (Checks, Settings, Watchlist), beside free space.
* Overview shows the same players twice (Live activity, Watchlist), and figures such as "2290 evidence" that call for no action.
* Three alerts and the briefing cover the upper right of the game.

Proposal for the first start, about a minute, skippable, and to be repeated from Settings:

1. **Vigil is connected.** Which Minecraft, which client, how many checks work there, and which key opens Vigil.
2. **Try an alert.** A sample alert appears where real ones do; the key opens the sample player's profile. The one thing to learn is
   learned by doing it: alert, key, evidence, your decision.
3. **Your choices.** How Vigil reports (on screen, in chat, sound), how sensitive it is, the key and the theme, with a live preview.
4. **Extras.** Auto Who, Fast Buy, the party detectors: off until chosen here. And what Vigil sends over the network: nothing, unless
   a denicker is on.

After that, one short hint on each page the first time it is opened, instead of explaining everything at the start.

Proposal for the interface:

* Wrap descriptions instead of cutting them; larger small text.
* Overview answers one question, "who should I look at?": one list, each with the reason in plain words and what to do.
* A plain verdict before the figures: "Hit from 3.9 blocks. 3.0 is the most vanilla allows."
* Compact alerts (one line), at most N at once, and held back while the player is fighting.
* Settings show the few that matter; the rest behind "Advanced". The search finds them all.
* Checks and Status show what works in this version of the game, and why the rest does not (step 5).

The page references change with this on purpose: each changed page is reviewed and recorded anew.

### Step 3: start with the game, built into Vigil

An option, off by default: Vigil waits in the background (a tray icon), notices when Minecraft starts, and connects. It works with
every client and version Vigil supports, **without a mod**.

* One waiting Vigil per user; several games at once; a list of what to connect to; "not now" and "never for this one".
* Vigil keeps a copy of itself in a fixed place, since today it is a file with the version in its name, anywhere on the disk. A small
  file there says where it is and which version (for step 8).
* The version is checked **before** Vigil is loaded. An unsupported one gets a message and is left alone.

### Step 4: reorganization and clean-up

* `vigil-ffi` goes: 5 300 lines (with its tests) that pass Rust values to Rust through C shapes. The frozen tapes hold every call
  across it, so new ones are recorded from the version before, and both are compared.
* One wording of suspicion instead of two; one line-ending style; the finished plans and reports into `docs/history`.
* The crates by what they are for:

| Folder | Holds |
|---|---|
| `core` | detection, services, file formats: no game, no operating system |
| `game` | what a version and a client look like: one profile each (step 5) |
| `platform` | Windows, Linux, macOS: loading, window, input, files, network |
| `ui` | the toolkit, its back ends, the pages |
| `app` | the program, and what runs in the game |

* C++ habits (its sorting order, its number formats) stay where they decide results, until a step has a reason to touch them.

### Step 5: game profiles

A profile says everything that depends on the version and the client, as data where possible:

* how to recognize it; the names of the classes, fields and methods Vigil reads; the window library; the renderer; the input;
* the game's rules: hitboxes, eye heights, reach, movement speeds, how exactly positions are sent;
* **which checks it supports.**

**Checks per version.** A check measures against the rules of one combat and movement system, so each profile states for each check:

| State | Meaning |
|---|---|
| On | Measured in this version with recordings of honest play |
| Trial | Works, but its limits are not proven yet: collects evidence, never alerts |
| Not available | The version does not have it, or does not show it. The Checks page says why |

For example, AutoBlock means blocking with a sword, which left the game with 1.9. AutoClicker means less where attacks have a cooldown. Reach must
know the weapon, since 1.21.11 has spears. New versions can also get checks of their own. A server can also change the rules
(Hypixel's games were made for 1.8 combat), so it counts too: which rules hold for a new client there is measured, not assumed.

**Vanilla 1.8.9 is the first new profile**: the same renderer, window and rules as today, other names. The probe game already runs with
Vanilla's names, so most of it is proven; it needs a live test.

Adding a version is then: its name table (made by a tool from Mojang's files), its profile, its recordings, its live test.

### Step 6: the new versions

| Order | Version | What is new with it |
|---|---|---|
| 1 | 26.1.2 | The first modern one: plain names, Java 25, modern OpenGL, new combat |
| 2 | 26.2 | Little; Vulkan can be tried as an option |
| 3 | 26.3 | SDL 3: window and input |
| 4 | 26.4, 26.4.1 | Vulkan |
| 5 | 1.21.11 | Scrambled names in several forms; Java 21 |

Each version is a release: Vanilla first, then Lunar Client. Checks start as "Trial".

### Step 7: Linux and macOS

* **Loading.** Windows' way does not exist there. Java itself can load Vigil into a running game (its "attach" interface). It warns
  about that since Java 21, and a later Java will forbid it unless the game is started with a permission. The mod (step 8) does not
  need it.
* **Linux first**: 26.x with Wayland and X11, then 1.8.9.
* **macOS second**: Apple and Intel processors in one file, Apple's signing rules, Vulkan over Metal. It needs a Mac to test on.
* To be replaced per system: fonts (GDI), sound (winmm), network (WinHTTP), clipboard, the launcher's window. Today the Windows
  calls are almost all in the `sys` files, so the places are known.

### Step 8: the AutoStart mod

See §5.

## 5. AutoStart: review of the plan

The central idea is right and stays: **a small starter, one Vigil, no second detection engine, manual start still works.** Changes:

1. **The built-in starter comes first (step 3), the mod last.** A mod needs a mod loader. Vanilla has none, and Lunar Client takes mods only from
   1.16.5 on, through Fabric, not in 1.8.9. The mod would miss the game Vigil supports today. The built-in starter covers all.
2. **The mod's real value is the way in.** It already runs inside the game, so it can load Vigil's library itself: no injection. That is
   the best way on Linux and macOS, and the least suspicious to antivirus programs. So it is "a starter that asks Vigil for its library
   and loads it", not only "a starter that opens Vigil.exe". It still holds no detection, drawing or version rules.
3. **What runs where.** The text says that Vigil.exe detects and draws. It does not: Vigil.exe starts Vigil *inside the game*, and
   detection and drawing happen there. The mod talks to the program for the start only.
4. **No installer exists**, so nothing registers a path. The fixed place of step 3 does, in a file instead of the Windows registry: the
   same on all three systems.
5. **Vigil does not update itself today.** That is a feature of its own, needs signed releases, and changes the promise that Vigil uses the network only
   for denickers. Not part of AutoStart.
6. **"Authenticated" is simpler than it sounds.** A pipe only the same user can open, and the game's process number taken from the operating system, not from
   the message. A secret adds nothing: every program of that user could read it.
7. **One JAR for all loaders is a wish, not a promise.** A loader finds a mod by its own description file, not by Java's SPI. Fabric, Quilt,
   NeoForge and new Forge fit into one file; Forge 1.8.9 may need its own. One source either way.
8. **Publishing.** Vigil.exe is not signed. A mod that starts an unsigned program looks like malware, to players and to mod sites.
   Signing comes before publishing. Modrinth also forbids mods that contain **or download** cheats, unfair advantages among them;
   whether it counts Fast Buy, the denickers or the highlight is to be asked first. Until then: GitHub.

**Revised vision.** *Vigil AutoStart is an optional, very small mod for players who use a mod loader. When the game starts, it finds the
installed Vigil, asks it whether this game is supported and wanted, and loads the Vigil library that Vigil names, after checking it.
It has no detection, no drawing and no version rules, and does nothing when Vigil is missing or says no. Players without a mod loader
get the same from Vigil's own background starter.*

## 6. Speed and simplicity: what is worth it

| Where | Today | Gain |
|---|---|---|
| Drawing | One OpenGL call sequence per shape; 0.9 ms per frame in the test game, its own drawing included | The largest: step 1 |
| Reading the game | One call into Java per value, for every player, 20 times a second | Read a player in one call, or skip what no active check needs: with step 5 |
| `vigil-ffi` | Values are packed, checked, copied and unpacked between two Rust parts | Less code more than speed: step 4 |
| The detection engine | 0.2 to 0.4 ms per game tick with 15 players (preview) | Little: leave it alone |
| Program size | Four complete fonts, 1.6 MB | About 1 MB: any time |

Each is measured before and after; a change that brings nothing measurable is dropped.

## 7. Risks

| Risk | Answer |
|---|---|
| No clean way to draw under Vulkan | The trial is part of step 1, before anything is built on it |
| Mojang removes OpenGL, or renames things | Names and renderers are data and back ends; each new version has a check that lists what is missing |
| False alerts in a new version | "Trial" never alerts; "On" needs recordings of honest play |
| A step blocks a fix of the current version | §3: fixes only flow up, no renames before 1.0-dev.37 |
| macOS refuses to load Vigil | A trial before the port; the mod as the way in |
| Lunar Client changes from within | Vanilla first in each version, Lunar second; the live check of §17 (VALIDATION) for each build |

## 8. For the user to decide

1. The built-in starter first, the mod later (§5).
2. The order of the versions: the 26 ones before 1.21.11 (§2).
3. The first start: four steps, one of them a real sample alert (step 2).
4. Later: a certificate to sign Vigil, and a Mac to test on.
