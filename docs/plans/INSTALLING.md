# Installing, starting with the game, updating

Step 3 of the [roadmap](../../ROADMAP.md). Branch `next-install`. Everything here is in Vigil.exe; Vigil.dll does not change.

**State (2026-12-23):** built and tested (N1–N8), but for what only a real computer shows (L35 in
[LIVE_VALIDATION.md](../LIVE_VALIDATION.md)). Updating by itself is complete and tested, and waits for a key
([RELEASE_PROCESS.md](../RELEASE_PROCESS.md) §7); until then Vigil tells of a new version and opens the download page (I11).

## Why

Vigil.exe waits for Minecraft as long as its window is open, connects once and closes. So a player starts it anew for every game, looks for
the file in Downloads, and learns about a new version by chance.

## What the player sees

**The first start** of a downloaded Vigil.exe asks, before anything else:

> **Install Vigil?** Then it starts by itself with Minecraft.
> * [x] Connect by itself when the game starts. Vigil waits beside the clock.
> * [x] Look for a new version every few hours. Vigil asks GitHub, nothing else is sent.
>
> [Only this time] [Install]

"Only this time" does what Vigil.exe did until now, and asks again next time.

**Beside the clock** (the tray): the V, with a menu: what it is doing, open Vigil, connect by itself (off: until Vigil is started again), start with
Windows, look for a new version (every few hours, now), remove Vigil, quit.
When it has connected, the game says so, as today. When it could not, a notification says why; a click opens the window with the details.

**A new version**: a notification, once per version. A click shows what is new, with "Update" and "Not now". A running game keeps its Vigil until
it is restarted.

**Removing**: from the menu, or from Windows' list of apps. It asks whether settings, records and history go too; the default is to
keep them.

## Where things are

| What | Where |
|---|---|
| The program | `%LOCALAPPDATA%\Programs\Vigil\Vigil.exe`, and `Vigil.previous.exe` after an update |
| Its data, as today | `%LOCALAPPDATA%\Vigil` |
| Start menu | `Vigil.lnk` in the user's own Programs folder |
| Windows' list of apps | `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Vigil` |
| Starting with Windows | value `Vigil` in `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`: `"…\Vigil.exe" --background` |
| Whether to look for updates, when it last did, what was told | `%LOCALAPPDATA%\Vigil\launcher.json` |

Everything belongs to the user: no administrator rights, no service, no driver, no scheduled task. Nothing is hidden: the program has its name, its
folder and its entry in the list of apps, and Task Manager can switch its start off.

## Decisions

| # | Decision | Why |
|---|---|---|
| I1 | **The version of the game is checked before Vigil is loaded.** The window's title and class must name a version this Vigil supports; any other game is left alone, and the window says which version it found | Vigil.exe took every LWJGL or GLFW window for the game. By itself in the background that would load Vigil into Minecraft 1.21, or into other programs |
| I2 | One waiting Vigil per user (a named object). A second `--background` ends at once; the window works beside it | Two could connect to the same game at the same moment |
| I3 | Waiting costs nothing one could notice: every two seconds the list of windows, nothing else; no OpenGL, no window of its own | It runs all day. Measured: under 0.1% of one core, 1.8 MB without the icon; hundreds of looks add nothing |
| I4 | A game that was tried is not tried again, whether it worked or not. Opening the window tries again | A failure must not repeat every two seconds |
| I5 | Installing copies the file that runs, checked by its hash after writing. The version in the list of apps is the file's | No download, nothing unpacked |
| I6 | A newer Vigil.exe that is started from elsewhere offers to replace the installed one; an older one never does | A download must not undo an update |
| I7 | A running program cannot delete itself. Removing moves it to the Temp folder, which Windows empties, and says so | The usual tricks (a helper script, a copy that waits) look like malware to virus scanners |
| I8 | An update is accepted only if a small signed file names it: version, size, SHA-256. ECDSA P-256, checked by Windows' own library; the public key is in Vigil.exe | A checksum beside a download proves nothing when the page itself was changed. No own cryptography, no third-party code |
| I9 | Only newer versions than the running one | Else an old signed version with a known fault could be offered again |
| I10 | An update is two renames: the running file to `Vigil.previous.exe`, the new one into its place. If the second fails, the first is undone. The new one must first pass its own `--self-check` | There is never no Vigil |
| I11 | Without a key in the build (before 1.0-dev.61, and on Linux and macOS) Vigil tells of a new version, whose name it reads from the release's `SHA256SUMS`, and a click opens the download page. It fetches no program and installs none | Asked for by the user (2026-12-23). A download by hand is as safe as today; replacing itself with something unsigned would not be |

## Who signs

The private key must not lie in the repository or in a place every workflow can read: it belongs to a GitHub *environment* "release" that only `master`
may use and that waits for a click of the owner. Then each published version has a person's yes, and a stolen token alone cannot publish an update. The
owner sets it up once ([RELEASE_PROCESS.md](../RELEASE_PROCESS.md) §7).

If the key is lost, installed copies stay on their version and people download the next one by hand. If it is stolen, a new key needs the same. Both
are bearable; that is why there is one key and no more machinery.

## Checks

Tests never touch the real places: every path is a parameter, as the launcher's data folder already is, and the registry of a test is a list in
memory. The few lines that call Windows' registry are therefore tried by a person, with the release that brings them.

| | Check | Passes when |
|---|---|---|
| N1 | Titles and classes of Minecraft 1.8.9 (Lunar, Vanilla, Forge), 1.21.11, 26.x, a browser, another GLFW program | only the supported ones are taken; every other is named or ignored |
| N2 | The frozen launcher references | equal, but for the scenarios I1 changes on purpose |
| N3 | Install, install again, install newer over older, older over newer, without write access, with a running copy | the files, the entries and the message each case should give; nothing half done |
| N4 | Remove, with and without the data | nothing left but what the table says; the data untouched unless asked |
| N5 | `--background` with the probe game: two games one after the other, two at once, one that fails, one of another version, a second `--background` | each supported game connected once |
| N6 | An hour of `--background` with no game | I3's numbers, no growth |
| N7 | Update: a good one; wrong signature, wrong hash, wrong size, older version, cut off, no answer, a new file whose self-check fails | only the good one is installed; after every other the old program still starts |
| N8 | The new windows, drawn in memory at 100% and 150% | equal to references looked at once |

Real installing on a real computer is a step for a person: it goes into the checklist of the release that brings it.
