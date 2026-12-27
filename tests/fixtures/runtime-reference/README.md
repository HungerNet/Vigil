# Recorded tapes of the probe game

What Vigil's runtime did in the probe game (`tests/probe-game`), call by call: every call of Java, clock, window call, file and log line, in order and with
its values. `runtime_parity.py replay` (CTest `runtime_reference`) runs today's runtime against them: it has to make the same calls
([docs/VALIDATION.md](../../../docs/VALIDATION.md)). No Java or window is needed.

| File | What |
|---|---|
| `tapes.txt` | For each tape its run (`script.variant`), the SHA-256 and size of the unpacked tape, and how many entries and calls a replay compares |
| `<script>.<variant>.vtape.xz` | The tape, packed with xz. Its command line is blank. Everything in it is the probe's: no tape names a user, a folder or a player |

The 15 runs are every script, the names of every kind of game, missing classes, Java failures at one call, and three runs in which calls into Java fail
all over Vigil (`jni-<seed>`).

**After a change that was meant** of what Vigil asks the game for or tells it: count `BEHAVIOUR` in `rust/crates/vigil-runtime/src/replay.rs` one up, look
at the first differences, and run `runtime_parity.py record`. It records only what gives its expected events and replays.

Tapes of a real game hold names and chat. They never come here.
