# Roadmap

What is still to do, in this order. What is done: [the history](docs/ARCHITECTURE.md#9-history). Why the larger parts are as they are: [DESIGN.md](docs/DESIGN.md).

## Now

| # | What | Done when |
|---|---|---|
| A1 | A security report that came in privately | Fixed, with a test: **in 1.0-alpha.5** |
| A2 | After it updated itself, Vigil Inject asks about a game that is already open, if "Ask before connecting" is on ([#9](https://github.com/HungerNet/Vigil/issues/9)) | The same: **in 1.0-alpha.5** |
| B1 | Fewer documents | **Done** |
| B2 | Reference tests that serve today's Vigil instead of the C++ code | **Done**: how they work is in [VALIDATION.md](docs/VALIDATION.md) |
| B3 | Technical debt: leftover settings in `config.json`; settings changed during a trace; a clipboard that tests can use (**done**). The probe game required on GitHub ([ARCHITECTURE.md](docs/ARCHITECTURE.md#8-technical-debt)) | It has been stable there for a while |
| C1 | Longer runs for what only collected evidence so far: shield breaking, lunges, hits into the past, a longer reach | **Done**: all alert but the longer reach, and honest play stays silent ([TRIED_AGAINST.md](docs/TRIED_AGAINST.md)) |
| C2 | AutoClicker for modern combat, NoSlow, and FastEat by the items' own times | **Done, without a new check**: NoSlow goes by them already; modern clicks look like a hand's, and those that wait for the weapon are TriggerBot's; FastEat works only on a server that is a 1.8, and waits for a recording of one |
| C3 | Reach in newer versions: remember far hits for longer | Known how often honest players do it, from many more real matches |

## Later

* **AutoCart**: a check for TNT minecarts that are placed and lit by a program. It needs recordings of players who do it by hand.
* A check for bridging, for hits through walls, for sprinting where nobody can, and for Fly in 1.8.9.
* Clips to share: a few seconds of a match as a file of their own.

## Needs people

* **Honest matches with "Beta checks" on**, one of them with Vigil Mod, and three to five on Hypixel with a modern version. If honest players stay clean, the checks there leave Beta; if not and it cannot be
  corrected, modern Hypixel is dropped.
* **Recordings** of elytra swaps (for the check Elytra swap), of a potion duel in 1.8.9, and of a server that is a 1.8 with a newer game on it.
* **Somebody with a Mac**, with a real graphics card, and **somebody with Linux**: how Vigil looks, its icon and notifications, what macOS says to the download, and Lunar Client's line for Java.
* The [open live tests](docs/VALIDATION.md#open-live-tests).

## Later

* ElytraFly, Step, and Phase as part of Fly; FastEat and FastBow on servers that are a 1.8; attribute swapping. What the checks do today: [CHECKS.md](docs/CHECKS.md).
* More limits of their own for each set of combat rules, and for opponents who play another version.
* Vigil Inject writes the line for Java into a launcher by itself, after asking.

## To decide

1. Stun slams and attribute swapping by hand are allowed on some servers. Does a profile say what its server allows?
2. Do Records and history stay one list for all servers, or one for each?
3. **Modrinth and CurseForge.** Modrinth forbids mods with unfair advantages. Whether Fast Buy, the denickers, and the highlight count is to be asked first. Until then: GitHub.
4. **A signature for Windows.** SignPath Foundation is free for open source, and accepts programs that load themselves into others; it wants a known project and two-factor sign-in for everyone with
   write access. Certum costs about 49 euros a year. A certificate for hundreds of dollars was decided against. A signature does not end the warning at once either.

## Rules

| Branch | What |
|---|---|
| `master` | Releases. A `1.0-dev.N` that passed all its checks may go there; an alpha is asked about first |
| `dev` | The current version |
| `next`, `next-<step>` | What is being built; merged when green, then deleted |

* New for a version of Minecraft or a server: checks begin in Beta.
* **Tested** means played by a person, **Auto-tested** by GitHub's computers, **Untested** by nobody ([COMPATIBILITY.md](docs/COMPATIBILITY.md)).
* What is meant to be faster is measured before and after; a change that brings nothing measurable is dropped.
