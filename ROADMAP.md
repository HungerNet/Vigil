# Roadmap

What is still to do, in this order. What is done: [HISTORY.md](docs/HISTORY.md). Why the larger parts are as they are: [DESIGN.md](docs/DESIGN.md).

## Now

| # | What | Done when |
|---|---|---|
| A1 | A security report that came in privately | Fixed, with a test: **in 1.0-alpha.5** |
| A2 | After it updated itself, Vigil Inject asks about a game that is already open, if "Ask before connecting" is on ([#9](https://github.com/HungerNet/Vigil/issues/9)) | The same: **in 1.0-alpha.5** |
| B1 | Fewer documents | **Done** |
| B2 | Reference tests that serve today's Vigil instead of the C++ code (below) | Each kind of fault that a removed test could find is still found by another |
| B3 | Technical debt: leftover settings in `config.json`; settings changed during a trace; a clipboard that tests can use; the probe game required on GitHub once it has been stable ([TECH_DEBT.md](docs/TECH_DEBT.md)) | Each on its own, with its test |
| C1 | Longer runs for what only collected evidence so far: shield breaking, lunges, hits into the past, a longer reach | Measured; honest recordings stay silent |
| C2 | AutoClicker for modern combat: not clicks a second, but how exactly each hit falls on the end of the pause. NoSlow and FastEat by the items' own times | In beta, with honest recordings |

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

## Needs people

* **Honest matches with "Beta checks" on**, one of them with Vigil Mod, and three to five on Hypixel with a modern version. If honest players stay clean, the checks there leave Beta; if not and it cannot be
  corrected, modern Hypixel is dropped.
* **Recordings** of elytra swaps and shields (for the checks Elytra swap and AutoShield), of a potion duel in 1.8.9, and of a server that is a 1.8 with a newer game on it.
* **Somebody with a Mac**, with a real graphics card, and **somebody with Linux**: how Vigil looks, its icon and notifications, what macOS says to the download, and Lunar Client's line for Java.
* The [open live tests](docs/LIVE_VALIDATION.md).

## Later

* ElytraFly, Step and Phase as part of Fly; FastEat and FastBow on servers that are a 1.8; attribute swapping. What gives each away: [DETECTION_FRAMEWORK.md](docs/DETECTION_FRAMEWORK.md).
* More limits of their own for each set of combat rules, and for opponents who play another version.
* Vigil Inject writes the line for Java into a launcher by itself, after asking.

## To decide

1. Stun slams and attribute swapping by hand are allowed on some servers. Does a profile say what its server allows?
2. Do Records and history stay one list for all servers, or one for each?
3. **Modrinth and CurseForge.** Modrinth forbids mods with unfair advantages. Whether Fast Buy, the denickers and the highlight count is to be asked first. Until then: GitHub.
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
