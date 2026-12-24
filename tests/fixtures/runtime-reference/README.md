# The C++ runtime's frozen tapes (RUST_PLAN P9, Stage 2)

What the C++ game runtime did in the probe game, call by call: every JNI call, component call, clock, window
call, file and log line, in order and with its values. Recorded from a fresh copy of **`4599a66`**, whose C++
runtime is 1.0-dev.33's, unchanged. There each of these runs gave its expected events, passed the tape's own
checks and replayed strictly ([P9_PLAN.md](../../../docs/history/P9_PLAN.md) §4.2, [docs/VALIDATION.md](../../../docs/VALIDATION.md)
§17). The C++ runtime was removed after 1.0-dev.34; the last commit that has it is `227451b`.

| File | What |
|---|---|
| `tapes.txt` | One line per tape: its run (`script.variant`), the SHA-256 and size of the unpacked tape, and the entries and outward calls a strict replay must compare |
| `<script>.<variant>.vtape.xz` | The tape (`VTAPE1`), packed with xz. The header's command line is blank, because it held the recording machine's paths. No tape names a user folder or a player: everything in it is the probe's |

**Which runs.** 38 of the 98 recorded there: the normal run of every script, every variant and every fault at least
once, and what else it takes to reach every region of the Rust runtime's source (`rust/crates/vigil-runtime/src/game`)
that all 98 reach. In the twelve `jni-<seed>` runs calls into Java fail all over the runtime (§17, planted JNI
failures); they have no expected events, only the tape.

**Checked by** `python tools/ci/runtime_parity.py replay --harness <vigil-runtime-harness.exe> --work <dir>`
(CTest `runtime_reference`, and CI). It needs no Java, window or C++ code. It refuses a tape whose bytes are not
the recorded ones, a tape without its line, and a line without its tape. A replay that compares fewer calls than
the manifest says fails.

**Never change them to make a check pass.** A difference means the Rust runtime no longer does what the C++
runtime did. An intended change of behaviour needs a review of what changes in the tapes, and a new recording
that says in this file which runtime made it (docs/VALIDATION.md §17).

**What Vigil does differently since**, by a line in the tape's header; a tape without the line is replayed as the
C++ runtime did it:

* `contextEndsWithWorld` (after 1.0-dev.36): a change of the world ends the game the sidebar showed. The C++ runtime
  went on with it for up to 0.5 s, and its diagnostics report counted a match more for each world change in that time.
* `savesAtClose` (after 1.0-dev.36): Vigil saves when the game's window closes. The C++ runtime did not.

**Not here**: tapes of a real game. Those hold names and chat, so they stay on the machine that recorded them.
