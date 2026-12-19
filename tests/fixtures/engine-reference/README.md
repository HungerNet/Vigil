# The C++ engine's last outputs (frozen reference)

Vigil's detection engine was written in C++ first and ported to Rust (RUST_PLAN.md P3–P5); the
Rust engine was proven byte-identical to it on every build. When the C++ engine was removed
(P5 completion, [P5_COMPLETION_PLAN.md](../../../P5_COMPLETION_PLAN.md) §3.3), its outputs on the
offline instruments were recorded here, so that every comparison that used to run against a live
C++ engine still runs — against what the C++ engine said.

Recorded from a clean build of commit `8a3d2b4` (1.0-dev.20, the last release with the C++ engine),
CI configuration, on 2026-11-29.

| File | Produced by (on `8a3d2b4`) | Checked by |
|---|---|---|
| `corpus.txt.gz` | `VigilParity out.txt` — the registry declaration, the corpus shapes, 2 912 full-state digests (7 scenarios × 416 configurations) and the full default dumps. SHA-256 of the uncompressed file `BD8432B13BF958C2064B0E2D593353B944D7CB42FCFDD0E456A066F2CC3FDFBB` | `tools/ci/engine_parity.py` (VigilParity through the engine host, and `vigil-parity`) |
| `generated-1000-20261127.txt.gz` | `VigilParity --generate <dir> --count 1000 --seed 20261127`, its `expected.txt` — per scenario one digest, summary, sinks and shadow line. SHA-256 `9C97E24A52B7ED319FF8AE6A23882DD58E3E291332F81E98286EC54507676944` | the same, per scenario (any count up to 1 000 with this seed) |
| `marks-300-20261128.txt.gz` | `VigilParity --marks <dir> --count 300 --seed 20261128`, its `expected.txt`. SHA-256 `30FFE6B7BBB6B743EF8CD5DA757778C89A0D0924C26F6B728856AD5C3564F3FC` | the same |
| `host-sessions.txt` | `VigilShadow --reference cpp <out> --count 1000 --trace tests/traces/golden-arena.vtrace` — the baseline tool with the per-session line added (docs/RUST_P5_COMPLETION_REPORT.md §3): one line per session (golden trace, corpus, 1 000 generated sessions with live-like host events, seed 20261127) with the C++ engine driving the engine host alone. A second run with the Rust engine driving alone produced the same 1 008 lines | `VigilShadow --primary` (CTest `shadow_mode`) |
| `runtime-outputs.txt` | RUST_PLAN P7D (not from `8a3d2b4`): `VigilShadow --runtime-reference <out> --count 1000 --trace tests/traces/golden-arena.vtrace` on the P7D switch build, 2026-12-18 — per session (the same 1 008) a fold of the runtime's outputs after every frame: chat alerts in three forms, the briefing clock and lines, highlight styles under five settings, hook triggers, `/vigil` lookups, the records note. In the same run each of the 28.5 million outputs equaled the pre-switch runtime code on the C++ engine model (`tools/shadow/runtime_reference.*`), so the file records what the C++ model-backed runtime said | `VigilShadow --runtime` (CTest `shadow_runtime`); after the P7D completion removes the view, alone |

The `.gz` files are gzip with a zero timestamp (`gzip.compress(data, 9, mtime=0)`), so the same
input always gives the same bytes. The three C++ tests that were removed with the engine (they
tested its units directly) are recorded in `tests/test-parity.json` (class `retired`).

## Changing a reference

Never to make a failing check pass. A difference means the Rust engine (or the host, or the
tooling) no longer reproduces what the C++ engine did: find out why first (VALIDATION.md §9).

Only an **intended behavior change** of the engine — reviewed like a change of the golden
expectation — may replace a file, in the same pull request as the change, with the reason. From
then on that file describes the Rust engine, not the C++ engine; say so in this table. Regenerate
with the tools of the new build — `VigilParity` (the corpus and generated `.gz` files: gzip the
outputs named above with a zero timestamp; since the P7D completion the marks scripts' `expected.txt`
is written by `vigil-parity --marks`, the C++ marks store having gone with the engine model) and `VigilShadow --reference host-sessions.txt --count 1000 --trace
tests/traces/golden-arena.vtrace` — and review the lines that changed. An intended change of the
runtime's chat, briefing, highlight or lookup behavior replaces `runtime-outputs.txt` the same way
(`VigilShadow --runtime-reference runtime-outputs.txt --count 1000 --trace
tests/traces/golden-arena.vtrace`).
