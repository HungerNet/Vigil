# Ask before connecting (Vigil Inject)

Asked for on 2026-12-24. **Built**; open: Q-e, a person tries it. Without it Vigil.exe connects as soon as it finds the game. Whoever loads other things into the game first wants to say when.
In [ROADMAP.md](../../ROADMAP.md) it belongs to step 3; the waiting Vigil is described in [INSTALLING.md](INSTALLING.md).

## What the player sees

A switch in the menu beside the clock, and in the question itself: **Ask before connecting**. Off from the start. With it on, once the game is found:

> **Minecraft 26.4.1 is open**
> Lunar Client 26.4.1
>
> [Not this time] [Connect]

* It waits as long as the game is open. Vigil can join a running game at any time, so nothing is missed by waiting.
* It does not take the keyboard from the game: it appears without being activated, in the corner of the screen where the clock is.
* The game may cover the whole screen. So a notification says the same, and a click on the notification shows the window.
* "Not this time", or closing it, holds until that game ends. "Open Vigil" still connects.
* If the game closes, the question goes away. With several games, one question after the other, each with its window's title.
* The Vigil mod is not concerned: there the game loads Vigil.

## Decisions

| # | Decision | Why |
|---|---|---|
| Q1 | The setting is in `launcher.json`, not in the settings in the game | It has to be known before Vigil is in the game |
| Q2 | "Connect by itself" and this are two switches; with the first one off, nothing is asked | One says whether Vigil looks for games, the other what it does when it finds one |
| Q3 | The waiting Vigil starts the window as a program of its own (`--ask PROCESS`), as for updates | The waiting one stays as small as it is, and has no window |
| Q4 | The window looks at the game again when "Connect" is clicked: same process, still a supported version | Windows gives a process's number to another one after it ends |
| Q6 | A game that has a Vigil already (the mod, or one that connected before) is not asked about | There is nothing to decide |
| Q7 | Vigil.exe started by hand connects at once to a game that is open; it asks only about one that opens later | Starting Vigil is the yes |
| Q8 | While a window that was started by hand is open and will ask, the waiting Vigil leaves the question to it | Not two questions about one game |
| Q5 | No countdown that connects by itself | Then it would not be asking |

## Steps

| # | What | Proof |
|---|---|---|
| Q-a | **Done.** The switch, kept in `launcher.json`; older files are read as "off" | tests of `Memory` |
| Q-b | **Done.** `Background`: a found game becomes a question instead of a connection; answers, the game's end, several games | `launcher_parity.py`, background: yes, no, closed while asking, two games, nothing to ask |
| Q-c | **Done.** The window's page, drawn like the others; not activated | the launcher's page comparison; the test game: its window keeps the keyboard |
| Q-d | **Done.** Vigil.exe started by hand asks too (Q7) | the launcher's tests |
| Q-e | A person: with another program loaded first, in a window and full screen | LIVE_VALIDATION.md |
