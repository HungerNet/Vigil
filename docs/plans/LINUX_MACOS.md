# Linux and macOS (ROADMAP.md, step 9)

Read on 2026-12-23 in Vigil's source and in the files of Minecraft 1.21.11 to 26.4.1. **State**, on branch `next-linux`: X1 to X4 are done, and X5 for Linux: Vigil
plays in the real 26.1.2 and 26.4.1 on Linux (GitHub's computer, a virtual screen, no graphics card), loaded by the test's Java. As a mod it plays there with Fabric too.

The mod was the first way in there. **Vigil Inject for both follows with 1.0-dev.58** (decided on 2026-12-25): [INJECT_LINUX_MACOS.md](INJECT_LINUX_MACOS.md).

## The idea

**Ask the game, not the system.** On Windows, Vigil takes everything from the system: the call that shows a frame, the window's messages, the clipboard. Written
again for X11, Wayland and macOS, each of those is three more programs. The game has solved all of it already, and Java's code is the same on every
system. What is written for step 8 (the game draws Vigil's picture) and step 7 (a mod loads Vigil) is the hard half:

| | Windows today | Linux and macOS |
|---|---|---|
| Loaded by | Vigil.exe, or the mod | the mod: Fabric or NeoForge |
| Starts in | `DllMain`, a thread | `JNI_OnLoad`, which Java calls: it brings the virtual machine along, nothing has to be found |
| A frame | hook of `SwapBuffers`; since 26 the game's interface where there is no OpenGL | the game's interface, always (`VigilToasts`) |
| Drawing | OpenGL, or the game's renderer | the game's renderer, always (`VigilPicture`): OpenGL, Vulkan and Metal are its business |
| Input for the menu | hook of the window's procedure | Vigil's own `Screen`: the game calls `keyPressed`, `charTyped`, `mouseClicked` … on it |
| The menu's key | the same hook | asked once a tick: `InputConstants.isKeyDown` |
| Clicks for Fast Buy | the same hook | the shop's chest is Vigil's own, made from the game's (below) |
| Size, pointer | `GetClientRect`, `SetCursor` | `Window.getWidth`; the pointer stays an arrow at first |
| Clipboard | user32 | `KeyboardHandler.getClipboard`, `setClipboard` |
| "Open folder" | `ShellExecute` | `Util.OS.openPath`; since 26.3 `Blaze3D.openPath` |
| Network | WinHTTP | Java's `HttpURLConnection`, on Vigil's own threads |
| Sounds | `PlaySound` | Java's `javax.sound.sampled` with the same tones; if the game's Java lacks it, a sound of the game |
| Text | GDI | Vigil's own reader of its four fonts (below) |
| Clock, files, threads | Windows, Rust | Rust; the local time from the C library |
| Data folder | `%LOCALAPPDATA%\Vigil` | `$XDG_DATA_HOME/Vigil` or `~/.local/share/Vigil`; `~/Library/Application Support/Vigil` |

`GuiEventListener`'s eight methods for keys and the mouse are the same, name and type, in 1.21.11 and in all five 26 versions.

**So the versions are those the game can draw in**: 1.21.11 and later. 1.21.11 has the same kind of renderer as 26.1.2, only that some of its classes are called otherwise
(`tools/names/changed-26.txt`). 1.8.9 goes its own way (below).

## Minecraft 1.8.9

It draws with OpenGL and knows nothing of pictures that others hand it, and the window belongs to LWJGL 2. So here Vigil's own classes stand where the
game calls them anyway (`game/hookless.rs`), for its mod with Forge:

| What | How |
|---|---|
| The picture | `VigilNotes` takes the place of the game's notes about achievements, the last thing that the game draws in a frame. Vigil draws after them with OpenGL, into the framebuffer that the game has bound; its functions come from the library that the game has loaded (`vigil-ui/src/sys/opengl.rs`) |
| Keys while no menu is open | `Keyboard.isKeyDown` of LWJGL 2, once in each client step |
| Input of the menu | `VigilOldInputScreen`: the game asks its open screen to look at each thing that the keyboard and the mouse did |
| `/vigil` | `VigilOldChatScreen`, instead of the game's chat |
| Fast Buy | `VigilOldShopScreen`, instead of the shop's chest |

A screen of the game's is replaced only if it is just that one, never one of another mod's. On Windows nothing changes: there Vigil has its hooks.
On macOS 1.8.9 goes the same way, since 1.0-dev.54; tried on GitHub's Macs only (X6).

## What it does not give

* **No Lunar Client, no Vanilla**: the mod needs a mod loader. [Vigil Inject](INJECT_LINUX_MACOS.md) is for them.
* **No Vigil.exe**: nothing to install. The mod is the whole program.

## How big it is

Every call into Windows in the parts that run in the game (counted in the source):

| Crate | Lines | Calls into Windows | On other systems |
|---|---|---|---|
| vigil-detection, -formats, -services, -app | 32 000 | **none** | as they are |
| vigil-ui | 10 600 | OpenGL 57, GDI 14, window 17, clipboard 5, sound 1, others | the lists of triangles, the drawing in memory and `flat.rs` as they are; `sys.rs` gets a twin |
| vigil-jni | 4 900 | finding Java 2 | as it is; Java hands itself over |
| vigil-runtime | 24 700 | network 12, window 8, clock 4, folders 2, resources 5, others | `sys/` gets a twin |
| vigil-platform, -handshake | 1 800 | all of it | left out: no hooks, no launcher to agree with |
| vigil-launcher | 5 800 | all of it | left out |

## The text

GDI draws Vigil's text from four fonts that Vigil brings along (Inter). Elsewhere Vigil reads them itself: [truetype.rs](../../rust/crates/vigil-ui/src/truetype.rs), without a
library. The four files need little: characters to shapes (`cmap`), shapes as curves (`glyf`), widths (`hmtx`). They have no kerning table that GDI would use either, so
the texts are equally wide up to rounding.

* Windows keeps GDI: its text is sharper at small sizes (it runs the font's own instructions for whole pixels), and nothing changes for anyone.
* The fixed-width face, which Vigil takes from Windows (Cascadia Mono, Consolas), is Inter elsewhere.

## Steps

| # | What | Proof |
|---|---|---|
| X1 | The font reader | On Windows, beside GDI: every character of the interface's texts at the sizes used, as wide within a pixel and in the same place |
| X2 | All crates but the platform, the handshake and the launcher compile for Linux; their tests run there | GitHub's Linux computer, with every push |
| X3 | Input through Vigil's `Screen` and the size through `Window`, for 26 on Windows too, behind a switch | `play.py` with it: menu, search, scrolling, typing |
| X4 | The library for Linux: `JNI_OnLoad`, the network, sounds and folders through Java | `play.py` in Fabric under Linux (Windows' own Linux, or GitHub's computer with a virtual screen) |
| X5 | The mod's file with three libraries: Windows, Linux, macOS (both processors in one) | `mod_checks.py` on each system |
| X6 | macOS | GitHub's Macs build it for both processors, run the tests and replay the 38 frozen recordings (all right on 2026-12-23). Then a person with a Mac |

**X3 as it is written** ([input.rs](../../rust/crates/vigil-runtime/src/game/modern/input.rs), [VigilInputScreen.java](../../java/src/VigilInputScreen.java)): the menu's
screen passes on keys, text, buttons, places and the wheel; the menu's key and the utilities' shortcuts are asked for with every pump; from 26.3 on the game has to be
asked for text while the menu is open. On Windows the switch is the variable `VIGIL_INPUT_FROM_GAME`, only together with `VIGIL_DATA_DIR`.

Fast Buy: while the shop's Quick Buy page is open, the game shows a chest of Vigil's ([VigilShopScreen.java](../../java/src/VigilShopScreen.java)), made
from the game's own with the same things in it. Every click on a place goes through one method of the game's, `slotClicked`; there a press of the left button
becomes the middle click that buys, and letting go does nothing. A chest that a mod has replaced stays the mod's, and Fast Buy does nothing in it. `play.py`
tries it in a chest that looks like the shop's (`VIGIL_SHOP_ANYWHERE`, only together with `VIGIL_DATA_DIR`); nobody has bought with it in the real shop.

The pointer's shape over text and buttons: the game asks for one with every frame (`requestCursor`), and Vigil says it where it draws.

X3 is worth having on Windows by itself: it needs no hook of the window, which other overlays also hook.

**X4 as it is written**:

* The library (`libvigil_dll.so`) has one entry, `JNI_OnLoad` ([elsewhere.rs](../../rust/crates/vigil-dll/src/elsewhere.rs)): a thread waits for the game and starts
  Vigil. No hook, no launcher, no look at other processes.
* The network, the clipboard, sounds and what opens a folder ([java.rs](../../rust/crates/vigil-runtime/src/java.rs)): Java's own classes, on Vigil's threads. The
  tests run them in a real Java ([tests/java.rs](../../rust/crates/vigil-runtime/tests/java.rs)).
* `/vigil` in the chat: Vigil shows a chat screen of its own ([VigilChatScreen.java](../../java/src/VigilChatScreen.java)), made from the game's, which keeps that
  command from the server.
* The 38 frozen recordings of 1.8.9 replay on Linux without a difference. Two things are looked at with other eyes there: `/` in the names of files,
  and the last digit of some of the C library's functions, which only the tests of the interface's curves ask for.

What the script finds in the real game (2026-12-23, Vanilla): 26.1.2 one of 49 wrong, 26.4.1 three of 49: the bots that snap, click evenly and
bridge with jumps were not always noticed. The same happens now and then on Windows with 30 frames a second ([MC_26.md](MC_26.md)).

**X5 as it is written**: the mod's file can carry the library for Linux beside the one for Windows (`make_mod.py --so`), and its Java part takes the one for the
system it runs on ([MOD.md](MOD.md)). `mod_checks.py` runs on both. On Linux Vigil works in 1.8.9 and 1.21.11 since 1.0-dev.47; until then it needed 26.1.2. On 2026-12-23 it was tried with Fabric in the real 26.1.2 and 26.4.1: 47 of 48 as expected in each; the bot that
bridges with jumps was not noticed, at 30 frames a second.

The library is built on Ubuntu 22.04 and asks for nothing newer than GLIBC 2.35; Validate checks that. Built on GitHub's newest it would ask for 2.43, which most
computers do not have yet.

**Linux, tried on 2026-12-24** on GitHub's computers with the code of 1.0-dev.49 and 50, as a mod, the whole of `play.py`: Fabric, NeoForge and Forge with 1.21.11,
26.1.2, 26.2, 26.3, 26.4 and 26.4.1, and 1.8.9 with Forge and Fabric (`play_1_8_9.py`). The only thing that was wrong is the bot that bridges with jumps: in 5 of 24 games
it was not noticed at all, in the others clearly. Each combination but 26.4 with NeoForge has noticed it at least once. That was the bot, in two
ways. Its hand swung every 4 ticks without regard to the jump, and in one of four cases Vigil saw 2 blocks in every jump instead of 3 (2 games). And it stood for a single
tick between two jumps, which the other client sometimes never hears of: it then sees one flight of 120 ticks (3 games). Now each jump has its three swings at the same
places, and the bot stands for two ticks: noticed in 54 of 54 rounds. A real player who jumps on without a pause can still look like one long flight; the checks were not changed.

* **Vulkan**: 26.4 with NeoForge and 26.4.1 with all three loaders, drawn by a driver without a graphics card (`tests/real-game/README.md`). The menu, the alerts and the highlight look
  as with OpenGL. 26.2 and 26.3 do not take such a driver.
* **Wayland**, in the compositor sway: 1.21.11, 26.3 and 26.4.1 in a window of Wayland's own; keys, text and clicks arrive. 26.2 took X11 there.
* **Memory** (`--long`), outside of Java: 26.4.1 with NeoForge and OpenGL, 20 minutes: 325 MB after 11 and after 20. With Forge and Vulkan, 15 minutes: 288 MB from the 6th to the 9th,
  then one step to 298, which stayed. The game without Vigil has no such step. Nothing grows steadily; where the step comes from is not known.

* **1.0-dev.53 with its seven new checks**, the whole of `play.py`: 1.21.11 with Fabric and Forge, 26.1.2, 26.2, 26.4 and 26.4.1 with NeoForge, 26.3 with Forge, 26.4.1 with Fabric, and
  1.8.9 with Forge and Fabric had nothing wrong. 26.3 with Forge needed a second game: at 30 frames a second only half of the hits with a mace have every tick around
  them seen, AutoMace needs five, and the test gave it 12 (now 24). 26.4.1 with Forge did not get to its end. That was Vigil's fault, on Windows too: the mod's file had no
  `pack.mcmeta`, and Forge then left out what it has for a world itself, so that blocks dropped nothing (corrected in 1.0-dev.54; `play.py` asks for the loot of a block now).

**X6, what GitHub's Macs can show** (2026-12-24, Apple silicon): Vigil starts, finds every class and member, draws through the game, suggests `/vigil`, notices a task that the
game threw away, and stops with the game (26.4.1 with Fabric and NeoForge, 26.4 with NeoForge). One whole game of `play.py` had nothing wrong: 26.4.1 with Fabric and
1.0-dev.52, drawn without a graphics card, before the seven new checks. Four whole games before it had 3 to 5 things wrong.

* Their graphics card is a virtual one, and with it the game's own interface is torn as well as Vigil's. With a driver that needs no card (Mesa's lavapipe, from
  Homebrew) both are whole: the menu, the search, chests, the hotbar. So the tearing is that card's.
* 1.21.11 and 26.1.2 want OpenGL, and that card has none. With Apple's own OpenGL that needs no card (`tests/real-game/mac-opengl.m`) they start, and so does 1.8.9.
* Typed text and Enter got lost in 4 of 5 games there. That was the test, not Vigil: it happened in the game without Vigil too. The way the test typed brought Finder to the
  front. It now presses the keys' own numbers and says when another program is in front (`tests/real-game/mac.py`).
* The first click in a chest got lost after the search had been typed into. That was the test too, and happened without Vigil as well: macOS took the letters for
  shortcuts with Fn, and Fn+C opened its Control Centre, which swallowed the next Escape and the next click. The keys now say that nothing else is held.
* In the games before that, both slowed down to 7 to 10 frames a second after about 8 minutes, and bots were missed. In the one that passed they did not. It had the new
  keys, and macOS's saving of timers was turned off as well; which of the two helped is not known.
* No Mac with a real graphics card has shown anything yet. A person with a Mac has to look.

**Every kind of Mac that GitHub gives for nothing, 2026-12-25.** No others are free: the "large" ones cost money, and macOS 14 is gone.

| Label | macOS | Processor |
|---|---|---|
| `macos-26`, `macos-latest` | 26.7 | Apple M1, virtual |
| `macos-15` | 15.8 | Apple M1, virtual |
| `xcode-27` | 27.0 | Apple M1, virtual |
| `macos-26-intel` | 26.7 | Intel |
| `macos-15-intel` | 15.8 | Intel |

Whole games, drawn without a graphics card. Every game with the released code of 1.0-dev.54 and of 1.0-dev.55 is counted (84 to 86 things to be right; 20 in 1.8.9):

| Game | 1.0-dev.54 | 1.0-dev.55 |
|---|---|---|
| 1.8.9 Fabric | right (d) | - |
| 1.8.9 Forge | right (e) | - |
| 1.21.11 Fabric | right (a) | - |
| 1.21.11 Forge | KillAura (c) | right (b) |
| 1.21.11 NeoForge | right (b) | - |
| 26.1.2 Fabric | right (e) | - |
| 26.1.2 Forge | - | right (a) |
| 26.1.2 NeoForge | edges, lag (d); right (d) | - |
| 26.2 Fabric | - | right (b) |
| 26.2 Forge | right (e); right (e) | - |
| 26.2 NeoForge | lag (d); lag (d) | lag (a); right (a) |
| 26.3 Fabric | edges (d); right (d) | - |
| 26.3 Forge | key (e); right (e) | - |
| 26.3 NeoForge | - | right (a) |
| 26.4 Fabric | mace (d); edges, mace, stun slam (d) | right (a) |
| 26.4 Forge | - | right (b) |
| 26.4 NeoForge | key, mace (e); edges (e) | lag (b); right (a) |
| 26.4.1 Fabric | right (c) | - |
| 26.4.1 Forge | right (b) | - |
| 26.4.1 NeoForge | right (a) | - |

(a) `macos-26`, (b) `macos-15`, (c) `xcode-27`, (d) `macos-26-intel`, (e) `macos-15-intel`. A dash: not played.

* **The Intel Macs are too slow** for some of the checks: 2 to 9 pictures a second when the game begins. "edges", "mace" and "stun slam" are bots that were not noticed, "key" is the menu's key that
  went by between two pictures. On Apple silicon none of these happened in these games.
* **"lag"**: FakeLag did not notice the bot that holds its steps back in fights. That is not slowness: it happened with 29 pictures a second and no tick left out too. The bot is held back
  one to four times in each of five short fights, and with few of them that is not enough to tell it from chance.
* **"KillAura"**: an honest player with a very bad connection was suspected (74 %, "Hit Dev1 while aiming 50° away"), with 29 pictures a second. It did not come again in the one game with 1.0-dev.55. Seen once more on 2026-12-26 with a connection that is slow without a pause: the view followed the opponent 19 to 22 ticks late. Corrected in 1.0-dev.66.
* **1.8.9 with Fabric on macOS 27**: in the first game, with a build on the way to 1.0-dev.54, the window stayed grey from beginning to end, while Vigil and the game went on. In the second one with Vigil and in two
  without it everything was drawn. Why is not known.
* From 26.2 on the game tries Vulkan first. On GitHub's Intel Macs that ends the whole game before it has a window (`abort()` in the virtual card's Metal), without Vigil too.
* The first key that a program gets there can be lost: macOS then loads what it needs for text, and the key is up again before the game has looked. The test presses F13 first.
* Two faults of Vigil's were found this way and corrected in 1.0-dev.54, for Linux too: copying and pasting in the menu did nothing in any version, and in 1.8.9 Vigil's questions to the internet were not answered.
* With two pixels a point ("Retina", a virtual display) the menu and the clicks in it and in the shop are in the right places (1.21.11 with Fabric, 26.3 with Forge).
