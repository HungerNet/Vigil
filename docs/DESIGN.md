# Design

For developers: the decisions behind Vigil's larger parts, and why they were made. How the parts fit together is in [ARCHITECTURE.md](ARCHITECTURE.md), how they are tested
in [VALIDATION.md](VALIDATION.md). The plans that this was condensed from are in Git ([ARCHITECTURE.md](ARCHITECTURE.md#9-history)).

## Drawing

The toolkit (`vigil-ui`) records a frame as a list of triangles; a back end draws it.

| Part | File |
|---|---|
| The list: corners, commands, changes of textures | `draw.rs` |
| Shapes, text, and clipping, which write it | `gfx.rs`, `font.rs` |
| Old OpenGL: 1.8.9 and the launcher | `gl1.rs` |
| Modern OpenGL, 3.2 core and later | `gl3.rs`, `sys/modern.rs` |
| In memory, without a graphics card: tests, and the launcher on Linux and macOS | `soft.rs` |
| As quads for the game's own renderer (below) | `flat.rs` |

* Colours stay `f32`: 8 bits would move the rounding, and pictures could not be compared for equality.
* **Nothing is drawn before the frame is complete.** A failure halfway leaves nothing on the screen, and the game's OpenGL state is untouched while pages ask the game for data.
* **Memory.** The first version gave the driver pointers to the corners, and it copied all of them at every call: 8 GB, and a frozen computer. So: OpenGL's own buffers, three by
  turns; every test program that draws limits its own memory first (`sys::limit_memory`); and a test that memory does not grow with the number of frames.
* Text comes from GDI on Windows, which is sharper at small sizes. Elsewhere `truetype.rs` reads Vigil's four fonts (Inter) itself.

## The game's names

Vigil finds everything in the game by name, and every client has other names. The runtime speaks one set, and one wrapper around the calls into Java translates it (`names.rs`):
MCP's names for 1.8.9, Mojang's of 1.21.11 for everything later.

| Game | Names in it | Table |
|---|---|---|
| Lunar Client 1.8.9 | readable | none |
| Vanilla, Forge, and Fabric 1.8.9 | scrambled; members only; Fabric's own | `names/1.8.9.txt` |
| 1.21.11 with NeoForge, Forge, Lunar Client | Mojang's | none |
| Vanilla and Fabric 1.21.11 | scrambled; Fabric's own | `names/1.21.11.txt` |
| 26.1 and later, every loader | readable, with some renamed since 1.21.11 | `names/26.txt`, a column for each version |

* The tables are made and checked against the real game files by `tools/names`. A test fails when the runtime uses a name that no table has.
* **What a table does not have does not exist.** An unknown name is never tried as it is: in a scrambled game `a` always finds something.
* **A short name is not unique**, so the class that declares a member is asked, not the class of the object.
* Where names are readable, Java sees the same calls in the same order as without the translator.
* Vigil takes only versions that it knows; it asks for the version before anything else and leaves another game alone.

**A new version** is a step in `tools/names/changed-26.txt`, a column in the table, a line in `Game`, code where something works in another way, and a game played by
[the script](../tests/real-game/README.md).

## 1.21.11 and later

A check sees the game only through one `PlayerFrame` for each player and tick. So the newer versions have a reader of their own (`game/modern/reader.rs`) that fills the same frame, and the
checks stay one code. Items and blocks are mapped onto the numbers of 1.8.9; what is new gets a stand-in that behaves alike.

* What differs from player to player goes to the checks beside the frame, as a **body** (`vigil_detection::body`): eye height, box, reach, margin, slowdown while using an item, gliding.
  It is read from the game (`LivingEntity.entityAttackRange`, `UseEffects.speedMultiplier`), so Vigil has no list of weapons.
* The server's position of a player is kept exactly there, in steps of 1/4096 of a block.
* The highlight is projected onto the screen and drawn with the interface (`highlight.rs`), only for players in a free line of sight.
* Which rules of combat hold depends on the server, not the version. How honest players of a version play is learned from recordings: until then a check is in Beta.

**Drawn by the game itself.** 26.4 draws with Vulkan. There, and on Linux and macOS always, Vigil gives its frame to the game's own interface renderer (`picture.rs`,
`java/src/VigilPicture.java`): the same corners, textures, and shader arithmetic, so it needs to know neither OpenGL nor Vulkan nor Metal.

* The game asks its notes in the corner (`ToastManager`) last in every frame. A class made from it takes its place, and from there Vigil is called: the substitute for the `SwapBuffers` hook.
* A triangle is a quad whose last two corners are the same. The game leaves out what shows its back and cuts only in whole units, so `flat.rs` turns and cuts by itself.
* The blur behind the menu is the game's own: on or off, once per frame. *Backdrop blur* above 1 makes it no stronger there.

## Linux and macOS

**Ask the game, not the system.** The game has solved windows, input, clipboard, and drawing for every system, and Java's code is the same on all of them.

| | Windows | Linux and macOS |
|---|---|---|
| Starts in | `DllMain`, a thread | `JNI_OnLoad`, which brings the virtual machine along |
| A frame, drawing | hook of `SwapBuffers`; the game's renderer where there is no OpenGL | the game's renderer, always |
| Input of the menu | hook of the window's procedure | a `Screen` of Vigil's (`VigilInputScreen`) that the game gives its keys and clicks |
| The menu's key | the same hook | asked once a tick |
| `/vigil`, and Fast Buy in 1.8.9 | the same hook | a chest and a chat screen made from the game's; one that another mod has replaced is left alone |
| Network, clipboard, sounds, "open folder" | Windows | Java's own classes (`java.rs`) |
| Data folder | `%LOCALAPPDATA%\Vigil` | `$XDG_DATA_HOME/Vigil` or `~/.local/share/Vigil`; `~/Library/Application Support/Vigil` |

**1.8.9** draws with OpenGL and knows nothing of pictures that others hand it. There Vigil's own classes stand where the game calls them anyway (`game/hookless.rs`): the game's notes about
achievements for the frame, `VigilOldInputScreen`, `VigilOldChatScreen`, `VigilOldShopScreen`.

The library for Linux is built on Ubuntu 22.04 and asks for nothing newer than GLIBC 2.35. What GitHub's computers have shown is in [COMPATIBILITY.md](COMPATIBILITY.md)'s list and in
[tests/real-game](../tests/real-game/README.md); no Mac with a real graphics card has shown anything yet.

## Vigil Inject

One program for each system, from one crate (`vigil-launcher`): the same window, questions, waiting Vigil, and settings. Only the system's part is written for each (`src/windows`,
`src/unix`, `src/unix/mac`).

### The way into the game

On Windows: `CreateRemoteThread(LoadLibraryW)`. On Linux and macOS (`vigil-attach`):

1. **Java's "attach", into a game that is open**: what Java's own tools do (`jcmd`): a file and a signal ask Java to open a socket, and an order goes through it. No other program's memory is touched, and no
   right is needed that the player does not have. Java 21 and later warn about it, and a later one will refuse ([JEP 451](https://openjdk.org/jeps/451)).
2. **`-javaagent:`, when the game starts**: for the day when the first is refused. The player writes the line that `vigil-inject --install` shows into their launcher.

Not `ptrace`, `LD_PRELOAD`, or `DYLD_INSERT_LIBRARIES`: they need more rights or look like an attack. **Lunar Client** starts its Java with `-XX:+DisableAttachMechanism`; Vigil respects that and does not look for
a way around.

The program for Linux needs nothing from the system, not even its C library: it speaks X11 and D-Bus itself, and asks `curl` or `wget` for the list of versions. On macOS it is an application in a
disk image, which Apple has not signed.

### Installing and waiting

| Decision | Why |
|---|---|
| No installer: the program copies itself into a folder of the user's. No administrator rights, service, driver, or scheduled task | The one file that is downloaded stays the only one |
| The game's version is checked **before** Vigil is loaded; any other game is left alone | Every LWJGL or GLFW window would else be taken for the game |
| One waiting Vigil for each user; it only looks at the list of windows, every two seconds | It runs all day: under 0.1 % of one core |
| A game that was tried is not tried again until somebody opens the window | A failure must not repeat every two seconds |
| A program that is being removed moves itself to the Temp folder, which Windows empties | Helper scripts look like malware |
| An older Vigil never replaces a newer one | A download must not undo an update |

On Windows: `%LOCALAPPDATA%\Programs\Vigil`, a shortcut, an entry in the list of apps, the value `Vigil` under `Run`. On Linux: `~/.local/lib/vigil` and `~/.config/autostart`. On macOS:
`Vigil.app` and `~/Library/LaunchAgents`. Its own settings are in `launcher.json`, because they have to be known before Vigil is in a game.

### Asking before it connects

* A switch, off from the start. A game that is found becomes a question in a window of its own (`--ask PROCESS`), which does not take the keyboard, and a notification.
* No countdown that connects by itself: that would not be asking. "Not this time" holds until that game ends.
* Who opens Vigil by hand wants it in the game that is open: it asks only about one that opens later. **The first window of a new version asks about an open game too**, because an update opens
  that window by itself.
* A game that has a Vigil already is not asked about.

### Updates

* An update is taken only if a small signed file names it: version, size, SHA-256; ECDSA P-256, checked by the system's own library, with the public key in the program. A checksum beside a download proves
  nothing when the page itself was changed. No own cryptography.
* Only newer versions than the running one, or an old signed one with a known fault could be offered again.
* Two renames: the running file to `Vigil.previous.exe`, the new one into its place after its own `--self-check`. If the second fails, the first is undone.
* On Linux and macOS Vigil tells of a new version and opens its page.
* The private key belongs to a GitHub environment that only `master` may use ([RELEASE_PROCESS.md](RELEASE_PROCESS.md)). If it is lost, people download the next version by hand; if it is stolen, a new key
  needs the same. That is bearable, so there is one key and no more machinery.

## Vigil Mod

One file for Fabric, NeoForge, and Forge (`tools/make_mod.py`), with the same library as Vigil Inject for every system: each loader looks for its own description and leaves the others' alone. Its classes are Java 8
bytecode, compiled against stubs, so no loader is downloaded and no Gradle needed.

`Library.java` writes the library into Vigil's folder (`mod/<hash>`, because Windows does not let go of one that another game uses) and has Java load it. Whatever goes wrong is one line in the
game's log, and the game starts without Vigil. By the name of its file the library knows that it is the mod's. Then it waits longer for the window, shows no message box, waits for the game's own thread, is never
unloaded, and says so in its claim on the game, so that Vigil Inject leaves that game alone.

**Waiting for the key** (`mod.waitsForKey`): the library claims the game and then only reads the keyboard (`wait.rs`), until the key that opens Vigil. A game in Wayland without X11 shows its keys to nobody; there the
button in the list of mods starts it.

**How it updates itself.** The file in `mods` cannot be replaced while a game runs on Windows, and a second one beside it is a mistake for some loaders. That file only unpacks and loads the library, so
a newer library can come from somewhere else:

1. A release has a second signed offer, `Vigil-Mod.update`. A running Vigil fetches it on a click, or by itself if the player switched that on, into `mod/next/`.
2. `Newer.java` checks signature and file at the next start: whatever else could write there must not be able to have the game load something.
3. **If a version does not do well**, an earlier one is used. Each start is counted, and the count is taken away when the game ends well or after ten minutes in a world. After two starts without that comes
   `mod/good/`, the last version that did well, then the file's own library.
4. The mod's Java classes stay old. They have a number (`Newer.CLASSES`), and an offer names the one it needs; players with an older file are then only told of that version.
5. The game's list of mods shows the version that runs (`game/mod_list.rs`).
6. "Replace the file in mods, too" is off: launchers know their files by their contents. If it is on, `Swap.java` does it after a game that ended well, in one step, and leaves links and other files alone.

From 26.1.2 on the loaders may load the mod in every version; in one that Vigil does not know, it does nothing but look for a newer Vigil.

**Licence.** Minecraft is not free software, and a mod runs as one program with it. An [additional permission](../ADDITIONAL_PERMISSION.md) allows it, as long as every contributor agrees to it.

## Whole matches

Vigil records a match as a film (`vigil-formats/src/film.rs`) and shows it with a server of its own (`vigil-runtime/src/film`), which the game joins like any other. So the game draws everything, with
the player's own textures, and Vigil needs no renderer. The server listens on 127.0.0.1 only, and nobody is judged on it.

* **Recording** (`game/film_recorder`, with one pair of `Eyes` for each kind of game): the game's thread reads up to 12 of the 17 × 17 columns around the player each tick (272 × 272 blocks in all, from the bottom to the top), and at once what is near players who
  move their arm; a section comes as one array and is compared with the last one. Each part of the work has a time after which it goes on with the next tick: 0.3 ms for blocks, 0.25 ms for what is no player, 0.08 ms
  for signs. Another thread finds the folder, makes room, packs, and writes, so a slow drive never holds the game. In a flat test world this took 0.17 ms a tick, and with 600 items on the ground 0.24 ms.
* **1.21.11 and later**: the game writes each section into a buffer, as it would for the network; the game's thread copies that once and compares a checksum, and the film's thread unpacks what is new. Before that it compares the numbers
  in which the game itself keeps the section, and skips what did not change; one round in four through the columns packs everything all the same, because a server can send other blocks in the same pattern. Its world is 24 sections deep: what is more than four sections below the player comes
  when they go down there. In a flat test world this took 0.18 ms a tick; with a ground of random blocks and 600 items, 0.44 ms.
* **SMPs** (`data.filmSmps`): there is no match there, so everything is recorded, in parts of half an hour. Each part has the whole world around the player in it. What is far away is forgotten while recording and
  compared when it is seen again. A portal ends the film and begins another: the Nether has its blocks at the same places.
* **What is not in it:** chests' contents (the game knows them only while the chest is open), sounds, experience, armour stands, and whatever is farther away than 8 columns; mobs and items farther away than 64 blocks. The
  chat only with a switch of its own, for it has private messages in it.
* **Watching** (`film/session.rs`) is the same for every version; a `Voice` says it in the words of one: `old.rs` for 1.8.9, `new.rs` for 1.21.11 and later. The numbers of packets, registries, and tags are in a table for each version, `film/26.3.txt` and so on, which
  `tools/replay/make_tables.py` makes from Mojang's server. A film is only watched in the version that it was recorded in.
* **The scoreboard and the player list** are read by the game's thread too: the scoreboard every 10 ticks, and 8 rows of the list each tick. Only what changed is written. In 1.8.9 the texts have their § codes; later Vigil writes
  their pieces, colors, and styles in the NBT of the network. (The game could write them itself, but needs up to half a millisecond for each until it has done it often.) A text is only taken apart when its hash is another one. A server's own fonts are lost. While watching, whoever is in the match is in the list as themselves, and the others get an entry of their own. In 1.8.9 each place in the list is a team, for that is what the game
  sorts by; since 1.21.11 it has a number. Older films have neither, and are watched as before.
* **Sounds** are not recorded, but follow from what is seen (`film/session/noise.rs`), so older films have them too. Whoever is hurt turns red and cries out, and a block that goes breaks into pieces. A step is heard at the distances at which the game itself
  makes one, with the sound of the block below (`noise` and `sounds` in the tables; `film/1.8.9.txt` is made by `tools/replay/OldSounds.java`). A block that appears near somebody who just moved their arm was placed. A hit sounds like the weapon
  and the way it was done (falling, sprinting, or from high above with a mace), if somebody close by moved their arm or held a spear out. 1.8.9 has no sounds for hits. Bows, pearls, potions, wind charges, and TNT sound when they appear, and some when they are gone.
  How well a hit was charged is not known: a weak one sounds like a strong one.
* **What flies** (pearls, arrows, wind charges) is told its speed in each step and its place once a second only. The game draws a new place at once, in the middle of its own way there: told in every step, a pearl jerked.
* **The next version** needs its table, a look at which of these packets it writes in another way (`new.rs` asks the protocol's number for that), and a test in the real game.

## Where files go

The larger kinds of files can each go to a folder of the user's (`vigil-formats/src/storage.rs`): there Vigil makes `Vigil/replays`, `Vigil/check recordings`, `Vigil/cards`, and `Vigil/exports`. A chosen folder has to be there: Vigil never
makes one, for a drive that is not plugged in would otherwise become a folder on another one. While it is missing, files go to Vigil's own folder. Both places are read, so older files stay in the lists.
A trace is written in Vigil's own folder and moved when it is whole. Everything small stays with the settings.

Until 1.0-alpha.13 the folders were `films`, `traces`, and `tapes`, and the files ended with `.vfilm`, `.vtrace`, and `.vtape`. `old_names.rs` renames them at each start.

## Secrets

Recordings are made to be looked at by others. Check recordings (`*.vcheck`; "traces" in the source) hold what a player's game could see, and "Make a copy to send" leaves names, chat, and addresses out. Developer recordings (`*.vdev`; "tapes"), for finding faults in
Vigil, hold every call, but never the Bordic key, what is typed into a text field, or the command line beyond what is known to be harmless (`secrets.rs`). The key is as many stars as it has characters, so that a tape still
replays exactly.
