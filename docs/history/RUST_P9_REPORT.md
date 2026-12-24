# RUST_PLAN P9 — the game runtime in Rust: report of Stages 1 and 2

Plan: [P9_PLAN.md](P9_PLAN.md) §5, Stage 1. Release: **1.0-dev.33**, published 2026-12-22 from `538359a`
(`509d9e2` merged into `master`).

**Stage 1 is done. The C++ runtime still drives, exactly as in 1.0-dev.32.** The complete Rust runtime ships
beside it: as a live, read-only shadow of the game reads, and as a preview behind a hidden switch. Offline it
does the same as the C++ runtime, call for call. §1 to §5 are Stage 1's report, as of its release.

**Stage 2, the switch, is released as 1.0-dev.34: the Rust runtime drives** (§6). Published 2026-12-22 from `97af9a8`
(`c00b7ab` merged into `master`). **L31 passed** the same day ([LIVE_VALIDATION.md](../LIVE_VALIDATION.md) §6.12).

**Stage 3, the removal of the C++ runtime**, has its own report: [RUST_P9_COMPLETION_REPORT.md](RUST_P9_COMPLETION_REPORT.md)
(§7). What is said below about the C++ side, the live shadow and the switches holds for 1.0-dev.33 and 1.0-dev.34.

## 1. What was delivered

| Step (§5) | Result |
|---|---|
| 1. C++ seams | The tape taps on every entry, JNI call, component call, clock, window call, file and log line; the shadow's steps; `VIGIL_DATA_DIR`; the `diagnostics.runtime` dispatch; one log writer (Rust) for the process |
| 2. `vigil-jni` | The JNI table and 43 functions, the recording proxy, the tape (`vigil-tape` 1), strict replay, the shadow's read-only JNI |
| 3. `vigil-runtime` | The whole runtime: class finder, bindings, sampler, chat, context, Fast Buy, world pass, alerts, menu, commands, registry and configuration, the engine, services and interface drivers, the failure policy |
| 4. Instruments | The probe game (6 scripts, 10 variants, 9 faults), `runtime_parity.py`, `host_parity.py`, `runtime_fixtures.py`, `transport_parity.py`, `vigil-runtime-harness`, `vigil-app-preview`, new fixtures |
| 5. Gate | §2 and §3 |

**The hidden switches** (`config.json`, read at game start): `diagnostics.runtime` (0 or 1: C++, 2: Rust),
`diagnostics.jniShadow` (on), `diagnostics.recordTape` (off; first 10 minutes or 256 MB). The shadow does not
run while a tape records or while Rust drives.

How to run every instrument: [VALIDATION.md](../VALIDATION.md) §17.

## 2. Validation

| # | Checked | Result |
|---|---|---|
| V1 | JNI table layout | 235 slots equal to the JDK's `jni.h` |
| V2 | Proxy forwarding | 72 calls and 44 results identical; decoded values exact |
| V3 | Recorder transparency | 74 of 74 probe runs give the same events with the recorder off |
| V4 | Recorder completeness | The Rust runtime replays its own tapes: 74 of 74, 14.1 million calls |
| V5 | Behaviour parity | The Rust runtime strictly replays the C++ runtime's tapes: 74 of 74, 14.0 million calls equal in order and value |
| V6 | Real Lunar tapes | Stage 2: needs L30's tapes |
| V7 | Live shadow in the probe | 74 of 74 runs without a difference |
| V8 | Binding report | Identical in every variant (part of V5). On Lunar: L30 |
| V9 | JNI hygiene | No new CheckJNI warning in any run; the reference and exception rules hold on every tape |
| V10 | Runtime decisions | 1,008 sessions, 531,338 frames, 28.5 million outputs, 2,758 texts: identical |
| V11 | Host, services, interface | Services: 1,000 generated sessions and 1,500 frozen ones, about 696,000 calls. Interface: 1,214 page captures against the C++ host (9 themes, 2 scales, 4,240 probes); 13 workflows, 283 settings, the 11 switch checks. All identical |
| V12 | Registry and files | 10 configuration scripts byte-identical; the log identical but for its time stamps; every tape's file writes compared by digest |
| V13 | World-pass OpenGL | 240 frames identical in pixels and state, and equal to the frozen fixture |
| V14 | Failure policy | 9 of 9: a panic at each of the 7 entries (one restart, then a stop, the game goes on, window messages pass); a write or a panic in the shadow stops the shadow alone |
| V15 | Cost | On V16's build: a frame costs 0.831 ms with C++ and 0.838 ms with Rust (1.01 ×), the world pass 0.083 and 0.085 ms (1.03 ×; limit 1.10). The shadow's reads: 0.33–0.77 × of the C++ reads'. `Vigil.dll` is 6,151,680 bytes with 2 exports; no new system library beyond what Rust's standard library uses |
| V16 | Fresh copy, CI configuration | The third check, on a fresh clone of `1fd10e9`, passes: a build with `/W4 /WX`, 37 of 37 CTest suites (none of the 222 probe runs had to be repeated), 218 Rust tests, `cargo fmt` and `clippy`, `validate_repo`, engine, services, formats and launcher parity, the launcher's self-check. The first two checks failed because of the probe game (§4) |
| V17 | Transport | 17 of 17 answers identical, from the binaries of V16. Offline: 14 (refused URLs, dead and silent servers). From Mojang's servers: a profile, an unknown name (404) and a body over 1 MB |

**How much of the runtime the tapes exercise.** The first scripts left large parts untouched, so a fault in
the order of two service events went unseen. Four scripts were added (`lobby`, `queue`, `commands`, `match`).
Covered regions of the Rust source, by replaying the C++ tapes:

| File | Before | After |
|---|---|---|
| `game/runtime.rs` | 57 % | 79 % |
| `game/mc.rs` | 56 % | 85 % |
| `game/alerts.rs` | 2 % | 91 % |
| `game/chat_language.rs` | 26 % | 83 % |
| `game/utilities_runtime.rs` | 74 % | 95 % |
| `game/minecraft_util.rs` | 71 % | 83 % |
| `game/sampler.rs` | 92 % | 94 % |
| `game/chat.rs`, `game/context.rs` | 89 %, 88 % | 89 %, 93 % |

What remains is mostly the branches for a Java call that fails or returns null, and text variants that V10
compares directly. Not exercised in the probe: the trace switch, *Copy report* and *Open folder* (they act on
the machine that runs the tests), and nick announcements (they need the network; V11 compares them). L30 lists
the first three.

## 3. Falsification

Each fault was planted in the Rust side, run and removed. **All 22 that apply to Stage 1 were caught.**

| Fault (§7) | Caught by |
|---|---|
| A JNI slot shifted | V1 |
| A `va_list` float read as a 32-bit value | V2 |
| The recorder skips the clock channel | V4 |
| `posX`'s obfuscated fallback misspelled | V5, obfuscated variant |
| One exception left pending | V9 |
| A local reference leaked in the sampler loop | The tape's reference rule |
| Server Y read from server Z | V7 |
| The block cache key's sign wrong | V5, every script with blocks |
| The chat reader keeps `[Vigil]` lines | V5 (`queue`, `match`, `commands`) |
| The team colour's white rule inverted | V5 (`lobby`, `queue`, `match`) |
| A binding note's arrow changed | V8 |
| The highlight's interpolation uses `posX` for `lastX` | V13 |
| An alert's click action reversed | V10 |
| `/vigil search` drops its first character | V5 (`commands`) |
| The menu-close path skips `displayGuiScreen(null)` | V5 (`bedwars`, `match`, `commands`) |
| The registry clamp uses `>` | V12 |
| The log's timestamp format | V12 |
| A services event reordered | V5 (`lobby`, `queue`, `match`). **Missed by the first scripts**; the reason the new ones exist |
| An identity answer from a stale view | V5, every script: the runtime's own digest check stops the services |
| The restart count | V14 |
| A shadow that writes chat | Refused; the shadow stops alone (V14) |
| A busy loop in the pump | V15 (2.96 ×) |
| A frozen reference or a tape tampered with | Stage 2, with the frozen tapes |

Seven more, one per comparison the table does not name, were also caught: the world change after its frame
(V10), three in the services and interface comparisons (V11), plain HTTP accepted (V17), a trace frame not
reported and a switch rounded differently (host tests).

## 4. Findings

* **Fixed: the order in which cached players are released.** C++ walks a hash map in a fixed order; the Rust
  sampler walked its own in a random one. The game saw no difference, but the call order differed. The new
  scripts found it on their first run.
* **Fixed: probe scripts that depended on the machine's speed.** Two fresh-copy gates failed because of the test
  game, not because of Vigil: Rust replayed the tape of every failed run exactly. Vigil's timers count real
  seconds (an alert repeats after 20 s, *Report* wants its second click within 3 s), and a busy machine reached
  them before the script's next step.
  * The first gate failed 7 of 74 C++ runs. The first fix then made it worse in one place: the script's cheater
    cheated for about 2 s only, which was too little for one variant at any speed. That fix had been tried on some
    variants, not on all. The second gate found it (3 C++ runs, 1 Rust run and 1 plain run).
  * Now the script waits for the alerts it needs. The comparison ignores the order of alerts raised together. A
    run in which the machine stalled for more than 200 ms and whose events differ is repeated alone, at most
    twice, and only if its tape replays. The probe suites no longer share the machine with other suites.
  * Checked: 74 of 74 with each runtime at normal speed, and 74 of 74 at 150 ms per
    frame, none of them repeated. Planted stalls reproduce both failures of the
    second gate and are repeated. A real difference still fails, at once or after the third slow run.
* **Measured: refusing to start unloads cleanly.** With another Vigil already in the game, `Vigil.dll` reports the
  failure and unloads, 10 of 10 times with each runtime. So does the path without a Java runtime.
* **Fixed: an unfair cost measurement.** The shadow's own cost figure counted the time to format what Rust had
  read, but not C++'s equivalent. With 17 players in the lobby it showed 1.19 × for reads that cost 0.74 ×.
  Only the instrument was wrong. The 2 ms limit that suspends the shadow still counts everything it does.
* **Kept as it is: nothing calls the runtime's shutdown** at game close, in C++ or Rust. A recording is not
  closed and the last second of settings may not be saved. The Rust runtime preserves this on purpose; it is
  P10's to change ([TECH_DEBT.md](../TECH_DEBT.md)).
* **Kept: one CheckJNI warning** of the C++ runtime (`CallIntMethod` without an exception check). Both
  runtimes give it.
* **Kept: two obfuscated fallbacks** (`getChatGUI`, `printChatMessage`) work only when the whole signature is
  obfuscated. Lunar uses MCP names.
* **The frozen page digests were for another graphics driver** than this machine's, so in Stage 1 the interface was
  compared live with the C++ host's preview instead. Since then 1.0-dev.29, the last release whose pixels were checked
  on the old driver, was run on this one: its 4,240 probes are the frozen ones, and its digests are now in the
  references. The interface matches them with either runtime's host: 1,214 pages and 774 toolkit scenes, 0 differences.

## 5. Deferred

| Item | To |
|---|---|
| Frozen tapes and log fixture, with their digests | Stage 2. Prepared since, with the checks of L30's tapes ([VALIDATION.md](../VALIDATION.md) §17) |
| V6 and V8 on real Lunar Client | Stage 2, from L30's tapes |
| Removing the C++ runtime, its suites and the switches | Stage 3 |

CI passes on `dev`, on `1fd10e9` too. It configures without `VIGIL_BUILD_RUST`, so it does not run the parity
tests of §2; the fresh-copy gate does. The plan for Stage 3 brings the ones that need no window into CI
([P9_COMPLETION_PLAN.md](P9_COMPLETION_PLAN.md) §5).

## 6. Stage 2: the switch (1.0-dev.34)

**What changed.** A `config.json` in which `diagnostics.runtime` is missing or `0` now means the Rust runtime; `1` keeps
the C++ one, with its live shadow, as the hidden fallback. If the Rust runtime cannot start, the C++ one takes over.
`vigil.log` names the runtime that drives. The runtimes themselves are those of 1.0-dev.33.

**L30** ([LIVE_VALIDATION.md](../LIVE_VALIDATION.md) §6.11, 2026-12-22) had one session of each kind:

| Checked | Result |
|---|---|
| V7, the live shadow | 33,433 pumps and 211,340 steps of real play, no differences; the Rust reads cost 0.43 × of the C++ ones |
| V6, the C++ runtime's tape | 208 s with two SkyWars games and the highlight: 8,501,520 calls equal in order and value. Nothing had to be fixed |
| The Rust runtime's tape | 321 s with the menu, commands, chat and *Copy report*: replays twice with the same outcome, 6,700,820 calls; never restarted |
| V8, the game's members | 175 looked up, the same ones found by both runtimes |

**The release checks.** The switch (`c021523`) passed the full gate on a fresh copy, with one exception:
`runtime_probe_shadow` failed on 2 of its 74 runs. Both exceeded only the cost limit, while other work ran on the
computer; no value differed. Repeated on the quiet computer, both passed, and so did all 74 runs on the released
commit. That commit adds only the full version number on a taskbar pin (the launcher's file description and the
pin's name; on a real taskbar it does not work yet, see TECH_DEBT); it was built again, with the tests of the launcher and the runtime. GitHub's checks passed on both, and on
the release itself. The published file matches its checksum and passes its self-check.

**What this does not show.** The user decided that one Lunar build is enough (P9_PLAN §8). No tape has a chat alert, the
briefing, Fast Buy, Auto Who, a party, a nicked player or the game's end. The menu and the commands are on the Rust
runtime's tape only, so there the two runtimes were compared in the probe game and not in Lunar. L31 covers these with
the Rust runtime driving.

**Instruments corrected on the way:**

* No test ran what a new install runs. All of them set `diagnostics.runtime`; now the Rust runs of the probe leave it out.
* A Rust runtime that could not start would have gone unnoticed in some tests, because the C++ one takes over and gives
  the same events. Every probe run now checks in `vigil.log` which runtime drove. Tried on seven logs, five of them wrong.
* The length of a tape in `summary` came from a clock that Vigil reads only on Hypixel or without a server: 11 s for a
  tape of 321 s. It now comes from the clock that is always read.

## 7. Stage 3: the removal

The C++ runtime, the live shadow, the C++ tools and suites and the two switches are removed after 1.0-dev.34. What was
removed, what replaced it, the validation (X1–X12) and the falsification against the frozen side alone are in
[RUST_P9_COMPLETION_REPORT.md](RUST_P9_COMPLETION_REPORT.md). The preparation (the session generators in Rust, the last frozen
references, the parity lines of the retired tests) was made on `dev` before it, up to `227451b`, the last commit with both
runtimes. Released as 1.0-dev.35; L32 passed. P9 is complete.
