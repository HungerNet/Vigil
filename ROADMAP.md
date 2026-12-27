# Vigil roadmap: after the Rust migration

What comes after [RUST_PLAN.md](docs/history/RUST_PLAN.md) (P1 to P10), in which order and why. Written 2026-12-22, while 1.0-dev.36 is being
tried live (L33); changed 2026-12-23 after the user's answers. Each step gets a plan of its own before its code. What follows after it: [FUTURE_ROADMAP.md](FUTURE_ROADMAP.md).

## What comes next

Planned on 2026-12-26, after 1.0-alpha.4; **nothing of it is begun**. In this order. Steps 1 to 9 below are released; what they still
lack is under "Needs people".

| # | What | Done when |
|---|---|---|
| A1 | A security report that came in privately. Details follow with its fix | Fixed, with a test |
| A2 | After it updated itself, Vigil Inject asks about a game that is already open, if "Ask before connecting" is on ([#9](https://github.com/HungerNet/Vigil/issues/9)) | A test plays it: update, open game, question |
| A3 | `SECURITY.md`: how to report a problem privately | It is there |
| A4 | The next alpha, with A1 to A3 | Published, after asking |
| B1 | Fewer documents (below) | Links are checked; no file of the program changes but comments |
| B2 | Reference tests that serve today's Vigil instead of the C++ code (below) | Each kind of fault that a removed test could find is still found by another |
| B3 | Technical debt: leftover settings in `config.json`; settings changed during a trace; a clipboard that tests can use; the probe game required on GitHub once it has been stable; [TECH_DEBT.md](docs/TECH_DEBT.md) brought up to date | Each on its own, with its test |
| C1 | Longer runs for what only collected evidence so far: shield breaking, lunges, hits into the past, a longer reach | Measured; honest recordings stay silent |
| C2 | AutoClicker, NoSlow and FastEat for modern combat ([FUTURE_ROADMAP.md](FUTURE_ROADMAP.md), part 3) | In beta, with honest recordings |

### B1: fewer documents

About 88 files with 1.6 MB, 1.15 MB of them finished plans and reports. What goes stays in Git, under a tag.

1. Comments in the code that point to an old plan say the reason themselves, or point to a document that stays.
2. `docs/history` becomes one page: what was done when, and the tag with the originals.
3. The plans in `docs/plans` are built: what still holds goes into [ARCHITECTURE.md](docs/ARCHITECTURE.md), the plans go.
4. This file and FUTURE_ROADMAP.md become one, with open work only.
5. LIVE_VALIDATION.md keeps the open tests and a short table of the finished ones; VALIDATION.md describes the tests that exist.
6. RELEASE_NOTES.md (still about 1.0-dev.17) goes. README and TRUST_AUDIT.md get shorter.

Kept as they are: privacy, compatibility, the release process, brand, code signing, what Vigil was tried against.

### B2: reference tests

They proved that the Rust code does exactly what the C++ code did. That is settled, and the C++ code is gone. What they are still good for is showing that
a change altered something nobody meant to change. So:

| Test | Then |
|---|---|
| `test_parity`: a list of what stands for each C++ test | Goes. The Rust tests themselves stay |
| `engine_parity`, `runtime_host_parity`: long generated sessions, compared byte for byte (the two slowest) | One shorter set, recorded from today's Vigil |
| `runtime_reference`: 38 tapes of the C++ runtime, 13 MB | A smaller set, recorded from today's Vigil, which can be recorded again after a change that was meant |
| Golden trace, pictures of the pages, services, honest recordings, probe game | Stay |

Before a test goes, faults are planted on purpose, and what is left has to find them. Only then may what imitates C++ go as well (its sorting order,
its number texts, the old shapes of the records), each on its own, with the results of the checks unchanged on the recordings.

### Needs people

Honest matches with "Beta checks" on, one of them with Vigil Mod; recordings of elytra swaps, shields and a potion duel in 1.8.9; somebody with a Mac and
somebody with Linux; the open live tests L35, L39, L41 (a match) and L42.

## 1. Goals

1. A faster and simpler Vigil, now that nothing has to look like C++ any more.
2. A better first start, and a clearer interface.
3. Vanilla, Lunar Client, Fabric, NeoForge and Forge; on 1.8.9 without NeoForge, which does not exist there.
4. Minecraft 1.8.9, 1.21.11, 26.1.2, 26.2, 26.3, 26.4 and 26.4.1, and new versions without a rebuild of everything.
5. Windows, Linux and macOS.
6. Vigil starts by itself with the game, installs itself and keeps itself up to date.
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
* **1.21.11 comes before the 26 versions.** Its shipped file has scrambled names (10 229 of 10 291 classes), but Mojang publishes the key,
  so a tool can make the tables. Vigil would need 134 fields and methods there: every one was found; 129 are the same in 26.1.2, by
  name and type, and 120 in 26.4.1. So what is written for 1.21.11 nearly works in 26.1.2, and 1.21.11 has neither Vulkan nor SDL.
  Its price is a table for each way the names appear at run time: Vanilla's scrambled ones, Fabric's own ("intermediary", published
  too), and what NeoForge and Lunar Client use, to be read in the running game. From 26.1 on there is one set of names for all.
* **The surface is small.** Vigil uses 30 classes, 67 fields and 106 methods of the game (`docs/reference/mcp-obfuscation-map.json`).
* The launcher and the runtime know a game window by the classes `LWJGL` and `GLFW…`; SDL's is a third one. Neither asks which
  version runs before Vigil is loaded.

## 3. Branches

| Branch | What | Rule |
|---|---|---|
| `master` | Releases | A `1.0-dev.N` that passed all its checks (the user's standing yes, 2026-12-23); anything else is asked first |
| `dev` | The current version | Fixes, and the finished steps from `next`: a release each |
| `next` | This roadmap | Gets every fix from `dev` the same day |
| `next-<step>` | One step at a time | Made from `next`, merged into it when green, then deleted |

* **Fixes only flow up**: `dev` → `next` → the steps. Nothing flows down but a release.
* **No moved or renamed files before 1.0-dev.39 is out and tried.** That is what makes merging hard. The reorganization (step 4) waits for it.
* Finished steps go from `next` into `dev`, each release with what is ready. Steps 1 to 3 are the first: 1.0-dev.39.

## 4. Steps

| # | Step | Needs | Where it is |
|---|---|---|---|
| 1 | Drawing without old OpenGL | — | 1.0-dev.39; drawing by the game itself, for Vulkan: 1.0-dev.43 |
| 2 | First start and interface | — | 1.0-dev.39 |
| 3 | Installing, starting with the game, updating | — | 1.0-dev.39; open: starting with Windows and removing it, tried by a person (L35); it replaces itself with a signed new version since 1.0-dev.61. [Asking before it connects](docs/plans/ASK_FIRST.md): 1.0-dev.47 (L42) |
| 4 | Reorganization and clean-up | 1.0-dev.42 to .47 tried by a person | 1.0-dev.66 |
| 5 | Game profiles; Vanilla and Forge 1.8.9 | 3 | 1.0-dev.40; Fabric 1.8.9: 1.0-dev.47 |
| 6 | 1.21.11: Vanilla, Fabric, NeoForge, Lunar Client | 1, 5 | 1.0-dev.42; open: a match on Hypixel (L39), whose recording then decides the limits of its checks |
| 7 | The Vigil mod | 6 | 1.0-dev.44, on GitHub; open: a match with it (L41), and Modrinth |
| 8 | 26.1.2, 26.2, 26.3, 26.4 and 26.4.1 | 6 | 1.0-dev.43; a match was played in 26.4.1 (L40) |
| 9 | Linux, then macOS | 7, 8 | Linux: 1.0-dev.44, for 26.1.2 and later; 1.21.11 and 1.8.9 (Forge) since 1.0-dev.47; tried by GitHub's computers only. macOS: built and tested by GitHub's Macs, whose drawing of 26.4 is too broken to show how Vigil looks; needs a person with a Mac. Vigil Inject for both: 1.0-dev.58 |

### Step 1: drawing

The interface produces lists of triangles, text and clip rectangles instead of calling OpenGL. Small back ends draw them.

* **Back ends**: old OpenGL (1.8.9) and modern OpenGL, both done, and one for Vulkan. The Vulkan one is decided by a trial in a running 26 version
  (step 8), in this order: hand the triangles to the game's own renderer (one way for OpenGL, Vulkan and all three systems), else hook
  Vulkan's present call.
  A window of its own over the game is the last resort: it does not work over exclusive full screen or on Linux under Wayland,
  which the game prefers since 26.3.
* **A back end that draws in memory, for the tests**: hosted runners have no usable OpenGL, so no page was compared there.
* **Speed**: each shape was a call of its own. A list is one call for many shapes.
* **Proof**: the first version equal to every frozen frame, pixel for pixel. After that the frames drawn in memory are the reference:
  equal on every computer, and what a graphics card draws must be close to them. Small differences in how things look are fine
  (decided 2026-12-23); in what Vigil detects none are. No page gets slower. Results: [DRAWING.md](docs/plans/DRAWING.md).
* The world highlight moves later (step 6, the first modern version): boxes projected onto the screen need no renderer of their own.

### Step 2: first start and interface

What the pages show today (rendered at 1280 × 720):

* The introduction is five cards of text. It explains the arithmetic ("a share of the remaining headroom") and never shows an alert,
  where the player will meet Vigil most. It appears only when the menu is opened for the first time.
* Descriptions are cut off with "…" on most pages (Checks, Settings, Watchlist), beside free space.
* Overview shows the same players twice (Live activity, Watchlist), and figures such as "2290 evidence" that call for no action.
* Three alerts and the briefing cover the upper right of the game.

The first start (agreed 2026-12-23): about a minute, skippable, and to be repeated from Settings:

1. **Vigil is connected.** Which Minecraft, which client, how many checks work there, and which key opens Vigil.
2. **Try an alert.** A sample alert appears where real ones do; the key opens the sample player's profile. The one thing to learn is
   learned by doing it: alert, key, evidence, your decision.
3. **Your choices.** How Vigil reports (on screen, in chat, sound), how sensitive it is, the key and the theme, with a live preview.
4. **Extras.** Auto Who, Fast Buy, the party detectors: off until chosen here. And what Vigil sends over the network: nothing, unless
   a denicker is on, and the check for updates (step 3), which can be switched off.

After that, one short hint on each page the first time it is opened, instead of explaining everything at the start.

Proposal for the interface:

* Wrap descriptions instead of cutting them; larger small text.
* Overview answers one question, "who should I look at?": one list, each with the reason in plain words and what to do.
* A plain verdict before the figures: "Hit from 3.9 blocks. 3.0 is the most vanilla allows."
* Compact alerts, two lines each. (Holding them back during a fight was dropped: that is when it matters who you fight.)
* Settings show the few that matter; the rest behind "Advanced". The search finds them all.
* Checks and Status show what works in this version of the game, and why the rest does not (step 5).

The page references change with this on purpose: each changed page is reviewed and recorded anew.

**Done** (branch `next-start`): the first start, the page hints, wrapped descriptions, Overview, plain words for every kind of evidence,
compact alerts, layouts for narrow windows, "Advanced" as one section of Settings, the menu key closes the menu
([UI_UX.md](docs/UI_UX.md)). **Open**: what the version of the game supports (step 5).

### Step 3: installing, starting with the game, updating

Today Vigil.exe waits for Minecraft as long as its window is open, connects once and closes. Missing: that it starts by itself, stays
out of sight, and connects to the next game too.

* **Installing.** No installer: Vigil installs itself. The first start asks "install" or "only run this time". Installing copies it to a fixed
  folder of the user (no administrator rights), makes the Start menu entry and an entry in Windows' list of apps to remove it. The one
  file that is downloaded stays the only one.
* **Starting with the game.** An option: Vigil starts with Windows, waits as a tray icon, and connects to every supported game. One waiting Vigil per
  user; several games at once; "not now" and "never for this one".
* **Updating.** Vigil asks GitHub for the newest release, shows what is new, and replaces itself on a click; the old version stays for a way
  back. A running game keeps its Vigil until it is restarted. An update is only accepted with a signature made with Vigil's own key
  (free, not a Windows certificate): the checksum beside a download proves nothing if the release page itself was changed. The check can
  be switched off; README's privacy promise and the first start say so.
* The version of the game is checked **before** Vigil is loaded. An unsupported one gets a message and is left alone.

### Step 4: reorganization and clean-up

In parts, with their order and proof: [docs/plans/REORGANIZATION.md](docs/plans/REORGANIZATION.md). In short:

* Done on `next-tidy`: `vigil-ffi` is gone, the part that passed Rust values to Rust through C shapes. Every frozen tape still replays.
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

**Vanilla 1.8.9 is the first new profile, Forge 1.8.9 the second**: the same renderer, window and rules as today, other names. Vigil did not work in either:
it knew second names for some fields and methods, but not for the classes. The names are translated on branch `next-profiles`, and the probe game behaves the same
with all three sets of names; it needs a live test. Plan: [GAME_PROFILES.md](docs/plans/GAME_PROFILES.md).

Adding a version is then: its name table (made by a tool from Mojang's files), its profile, its recordings, its live test.

### Step 6: 1.21.11

The first modern version: new combat and movement, modern OpenGL, GLFW, Java 21, and the name tables of §2. Order: Vanilla, Fabric,
NeoForge, Lunar Client. Checks start as "Trial".

**Released** in 1.0-dev.42. It plays in GitHub's real-game test with every loader, and in Lunar Client 1.21.11 with and without its Fabric.
Plan: [MC_1_21_11.md](docs/plans/MC_1_21_11.md).

### Step 7: the Vigil mod

See §5 for what it is and why. One file for Fabric, NeoForge and Forge with the same library in it: **released** in 1.0-dev.44, beside the
injection in the same release of GitHub ([MOD.md](docs/plans/MOD.md)).

### Step 8: the 26 versions

| Order | Version | What is new with it |
|---|---|---|
| 1 | 26.1.2 | Plain names, Java 25; 12 of the 193 members changed |
| 2 | 26.2 | Little; Vulkan can be tried as an option |
| 3 | 26.3 | SDL 3: window and input |
| 4 | 26.4, 26.4.1 | Vulkan; what is on the screen moved to other classes |

**Released** in 1.0-dev.43: all five, with a third back end that hands Vigil's picture to the game's own renderer (step 1). Plan: [MC_26.md](docs/plans/MC_26.md).

**How much support.** Seven versions, four clients and three systems are more combinations than anyone can play through. So two levels:
**tested** (played live for each release: 1.8.9, 1.21.11 and the newest 26) and **should work** (the automatic checks pass, nobody played it).
Status shows which one it is.

### Step 9: Linux and macOS

Plan: [LINUX_MACOS.md](docs/plans/LINUX_MACOS.md). In short:

* **Loading.** Windows' way does not exist there. The mod needs none, so it was the first way in. Since 1.0-dev.58 there is Vigil Inject too, for a game
  without a mod loader ([INJECT_LINUX_MACOS.md](docs/plans/INJECT_LINUX_MACOS.md)): through Java's own "attach", about which Java warns since version 21 and
  which a later one will forbid, or by a line in the launcher, which stays allowed.
* **Everything else through the game**: it draws Vigil's picture (step 8), and it has input, clipboard and folders for every system already. So hardly
  anything has to be written for X11, Wayland, Vulkan or Metal. This works from 1.21.11 on; 1.8.9
  has a way of its own, by the few places where the game calls classes that Vigil can put there.
* **Linux first, macOS second**: that one needs a Mac to test on.

## 5. One Vigil, two ways in

The first plan was *AutoStart*: a mod that finds and starts Vigil.exe, which then connects. Instead, Vigil's own background start (step 3)
does the same for every client, with or without a mod loader, so such a mod would add nothing on Windows.

| | Vigil (the program) | Vigil (the mod) |
|---|---|---|
| For | Every client, also without mods: Vanilla, Lunar Client 1.8.9 | Fabric, NeoForge, Forge |
| Way in | Loads Vigil into the running game | The game loads it: nothing is injected |
| Contains | The Vigil library | **The same** Vigil library, for each system, and a few lines of Java |
| Needs the other one | No | No |
| Updates | Itself (step 3) | As mods are updated |

* **Not two versions of Vigil.** Both carry the same library, made by the same build of the same release. The mod only loads it.
* What falls away with AutoStart: finding the program, starting it, talking to it, proving who is talking.
* Both at once is no problem: Vigil already notices that it is running in a game and does not start twice.
* **To prove first**, with a trial: a mod that loads the library under Java 8, 21 and 25 in each loader. Minecraft loads its own libraries the same
  way, but Java 25 has started to restrict it.
* **One file for all loaders**: each looks for its own description file and leaves the others' alone.
* **Publishing.** Modrinth forbids mods that contain or download cheats, unfair advantages among them. Whether it counts Fast Buy, the
  denickers or the highlight is to be asked first. Until then: GitHub.

### Signing (Windows)

Not worth 300 dollars, and not needed to go on. **SignPath Foundation is the way to try first.** A signature does not end the SmartScreen warning at once either: Windows builds up trust over
time. What there is (read 2026-12-23):

| Way | Price | Conditions |
|---|---|---|
| None, as today | 0 | Checksums on the release page; the warning stays |
| SignPath Foundation | 0 | See below; the publisher shown is SignPath Foundation |
| Certum, for open source | about 49 euros | Open source, not commercial; a person's name as publisher |
| Azure Artifact Signing | 9.99 dollars a month | Persons only in the USA and Canada |

**SignPath and programs that load themselves into others** (its [terms](https://signpath.org/terms) and [project list](https://signpath.org/projects), read
2026-12-23). No case was found of a project refused, or a certificate withdrawn, for that. The list holds several that do it: me3 (loads mods into
FromSoftware's games), OpenSpeedy (changes a game's speed), asdf-overlay (overlays in games), Pengu Loader (League of Legends). What stands in the way is
something else:

* **Reputation**: "we cannot sign binaries based on source code that nobody knows". Vigil is new; this is the likeliest reason for a no.
* **"No hacking tools"**: nothing that gets around the protections of the system it runs on. Vigil does not, and the application says so
  first: what is loaded where, no other program touched, nothing hidden, how to remove it.
* **To do before applying**: a licence (done), a way to uninstall (step 3), a [privacy policy](docs/PRIVACY.md) that names every service asked
  (Mojang, Bordic, GitHub; done), a page ["Code signing policy"](docs/CODE_SIGNING.md) (done; SignPath's own sentence is added when it says yes), a link to the
  privacy policy in the window that installs Vigil (SignPath asks for the policy "during installation"), two-factor sign-in for everyone with write access,
  and a release in the form to be signed.

Apply after step 3 is released. If the answer is no: checksums as today, or Certum.

The mod is not a program that Windows checks at its start, so it does not need one.

## 6. Speed and simplicity: what is worth it

| Where | Today | Gain |
|---|---|---|
| Drawing | One OpenGL call sequence per shape until 1.0-dev.36 | Step 1: Overview from 7.9 to 2.9 ms per frame (preview) |
| Reading the game | One call into Java per value, for every player, 20 times a second | Measured 2026-12-24 (26.4.1 with Fabric, a match against test players): 0.24 ms per frame in the middle, 0.43 ms in 95 of 100. Little while few players are near; to be measured in a full Hypixel lobby before anything is changed |
| The detection engine | 0.2 to 0.4 ms per game tick with 15 players (preview) | Little: leave it alone |
| Program size | Four complete fonts, 1.6 MB | None: tried 2026-12-24 and dropped. Windows draws text differently with cut-down font files, so nearly every page changed |

Each is measured before and after; a change that brings nothing measurable is dropped.

## 7. Risks

| Risk | Answer |
|---|---|
| No clean way to draw under Vulkan | A trial at the beginning of step 8, before anything is built on it |
| More combinations than can be tested | Two levels of support (step 8) |
| Mojang removes OpenGL, or renames things | Names and renderers are data and back ends; each new version has a check that lists what is missing |
| False alerts in a new version | "Trial" never alerts; "On" needs recordings of honest play |
| A step blocks a fix of the current version | §3: fixes only flow up, no renames before 1.0-dev.38 |
| macOS refuses to load Vigil | A trial before the port; the mod as the way in |
| Lunar Client changes from within | Vanilla first in each version, Lunar second; the live check of §17 (VALIDATION) for each build |

## 8. Decisions

Decided 2026-12-23: 1.21.11 before the 26 versions; Fabric and NeoForge too; self-updating; the first start in four steps with a sample
alert; no certificate for hundreds of dollars; Vigil installs itself; "tested" and "should work" as levels of support; a program and a mod with the same library
instead of AutoStart; the source under GPL-3.0, with an [additional permission](ADDITIONAL_PERMISSION.md) to combine Vigil with Minecraft.

Open, for the user:

1. Later: a Mac to test on.
