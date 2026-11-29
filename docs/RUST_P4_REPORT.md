# Rust migration — P4 implementation report

Phase P4 of [RUST_PLAN.md](../RUST_PLAN.md) §7: the Rust engine in `Vigil.dll`, in shadow mode.
Plan: [P4_PLAN.md](../P4_PLAN.md). **P5 was not started.**

| | |
|---|---|
| Status | ✅ implementation criteria met (P4_PLAN §6.1) · ✅ **live exit criterion met** (1.0-dev.16/17, LIVE_VALIDATION L20, on the user's report; §7) — **P4 complete**. Sections 4–9 were completed by the P5 audit |
| User-visible change | One row in Status → Diagnostics (**Engine parity**) and one section in the Diagnostics report. Nothing else: the C++ engine drives every result; the Rust engine writes no file; no format changed; no C++ engine code changed |
| Evidence | The shadow, built exactly as in the DLL (host + `vigil_rs.lib` through the C ABI), agrees with the C++ engine on the golden trace, the corpus and 1 000 generated sessions with live-like host events (UI marks actions, world changes, session resets, history files) — 0 differences; it reports each of 8 injected faults; P3 parity still holds byte for byte under the static CRT; the digests it compares are proven twins on every frame of 1 000 scenarios |

---

## 1. Audit of P3

Before any P4 code, every P3A and P3B exit criterion was re-run on a separate, clean build of the
committed tree (`da34d26`, released by the user as 1.0-dev.15). Details in
[P4_PLAN.md](../P4_PLAN.md) §1.3; summary:

| Criterion | Re-verified |
|---|---|
| P3A — full state byte-identical (corpus × 416 configurations, 1 000 generated scenarios), golden outcome, determinism | ✅ CTest 10/10 (`engine_parity` 766 s: corpus 2 912 digests, 1 000 `variant`/`summary`/`sinks` lines, 300 marks scripts — all IDENTICAL); `replay-check --strict --engine` ✅; `VigilParity` twice byte-identical (SHA-256 `BD8432B1…`, as recorded in P3A and P3B) |
| P3B — test parity | ✅ 54 C++ tests, 53 mirrored; 438 = 427 + 11 host-only |
| No C++ behavior change since P1/P2 | ✅ only the user's launcher title fix in `src/`; `src/detection` untouched |
| Gates | ✅ suites 66 / 550, fmt, clippy, `cargo test`, `--self-check` |

The code audit (P4_PLAN §1.2) fixed what P4 had to respect: configuration crosses as documents
(P3B finding A1); the UI mutates marks between pumps and the engine binds marks during a frame, so
marks are mirrored by revision *before* each frame; the history is read once and never written by
`saveHistory`'s merge, so the shadow gets the same bytes once; the shadow must have no path and no
sink; **the trace format writes non-finite numbers as 0, so frames must not cross as trace text**;
the full parity dump is megabytes in a long session, so per-frame comparison needs digests.

## 2. What was built

| Area | Contents |
|---|---|
| `rust/crates/vigil-ffi` (new, ≈ 700 lines) | `vigil_rs.lib`: the C ABI (`abi.rs` — the workspace's only `unsafe` module; boundary structs; 16 exported functions; validation and bounds; `catch_unwind` in every entry point; a recording panic hook; poisoning) over a safe wrapper (`shadow.rs`: the engine with no path or sink; schema check; configuration and marks documents; history bytes; digests; dump). Tests: `tests/abi.rs` (4) |
| `vigil-detection` | `digest.rs` (new): pulse, sweep, marks and configuration digests, with a unit test that a single-field difference always changes a digest; `Engine::load_history(bytes)`; `vigil-parity` writes a `shadow` line per generated scenario |
| `src/shadow` (new, C++) | `vigil_rs.h` (the C ABI, hand-written), `shadow.{h,cpp}` (the host: start checks, mirroring, marshalling, comparison, sweep schedule, difference report, cost budget, status), `digest.{h,cpp}` (C++ twin of `digest.rs`), `dump.{h,cpp}` (the `VigilParity` full-state dump, moved unchanged from `tools/parity`) |
| DLL (`src/game/runtime.*`) | The shadow mirrors `resetSession`, `onWorldChanged`, `onFrame` (with configuration and marks before it) and stops with the game; history bytes read right after the C++ engine read them; hidden switch `diagnostics.engineShadow`; status into `RuntimeStatus` |
| UI (`src/ui/app.h`, `page_status.cpp`) | `ShadowInfo` in `RuntimeStatus`; Diagnostics row **Engine parity** with a tooltip; report section `[Rust engine (shadow)]` (no player names) |
| Tools | `tools/shadow/shadow.cpp` → `VigilShadow` (new): trace, corpus, generated sessions with host events, sensitivity, bench. `tools/parity/parity.cpp`: the dump moved out; `shadow` lines. `tools/ci/engine_parity.py`: `shadow` lines explained, counted, required |
| Tests | `tests/shadow_tests.cpp` (new, CTest `shadow`): 9 tests, 52 expectations. CTest `shadow_mode`: `VigilShadow --all --count 1000` |
| Build / CI | CMake: `vigil_shadow_core`, `vigil_shadow`, `VIGIL_RUST_ENGINE` (cargo custom command, imported `vigil_rs`, `std`'s system libraries); `rust/.cargo/config.toml` (`+crt-static`). CI: toolchain before configure, `-DVIGIL_RUST_ENGINE=ON`, the DLL must contain the Rust engine |
| Docs | P4_PLAN, this report; RUST_PLAN (status, §6.2, §6.3, §7, §8, §10.4); ARCHITECTURE (§1, §2, §4, §5, §7); VALIDATION (§1, §2, §6, §7, §9, §11 new); LIVE_VALIDATION (tools, L20, checklist, §6 new); TECH_DEBT; README; rust/README; `rust/Cargo.toml` |

## 3. Design decisions

1. **Frames cross as `#[repr(C)]` mirrors, not as trace text.** Reusing the trace format would have
   cost no new marshalling code, but it writes non-finite numbers as 0 — a NaN from the game would
   reach the two engines as different values and appear as an engine difference. The flat structs
   are what RUST_PLAN §6.1 specifies; strings are `{ptr, len}` into the C++ frame (no copy on the
   C++ side), booleans are bytes (never Rust `bool`), the context is validated. `abi.rs` proves that
   a frame through the ABI drives the engine exactly as the frame itself, NaN payloads included.
2. **A hand-written header, checked at run time.** No `cbindgen` (no third-party crates). Instead
   `vigil_rs_layout_digest()` hashes every struct's size, alignment and field offsets in Rust, the
   host computes the same with `sizeof`/`alignof`/`offsetof`, and the shadow refuses to start on a
   mismatch — as it does on another ABI version, a `panic = "abort"` build, or another schema.
3. **Digests, not text, every frame.** The `VigilParity` dump is the exact instrument of P3 but
   reaches megabytes; formatting it 20 times a second inside the game is not acceptable. The
   *pulse* covers everything in the dump that is not an unbounded list after every frame; the
   *sweep* covers the lists one record at a time (every record at least every 100 frames); the
   *marks* digest covers the user's marks. Each hashing step is a bijection of the state, so a
   single differing field *always* changes the digest. The digests exist twice (C++, Rust), so they
   are proven twins on every build (`shadow` lines in `engine_parity.py`).
4. **Marks before the frame, by revision.** The C++ host lets the UI change marks between pumps and
   lets the engine bind names during a frame. The shadow pushes the C++ marks (as the document
   `Marks::save` writes — key order, byte for byte) whenever the revision changed, *before* the C++
   frame, and compares the marks after it; a binding is therefore performed by both engines and
   compared, not copied.
5. **One difference per run.** After a difference the engines no longer hold the same state; every
   later frame would report it again. The shadow stops comparing, writes a report that contains
   everything needed to classify it, and says so. "Engine parity: N differences" (RUST_PLAN §6.3)
   is therefore counted per session.
6. **The game first.** The shadow holds only a `const Engine&`; the Rust engine has no path or sink;
   every entry point catches panics (a caught panic stops the shadow, never Vigil); it suspends
   itself above 2 ms per frame (average over 200 frames); `diagnostics.engineShadow` switches it
   off. The cost budget is not active offline (a loaded CI machine must not stop a run).
7. **Static CRT everywhere in Rust.** One C runtime in the DLL (RUST_PLAN §6.2). Applying
   `+crt-static` to the whole workspace means the CRT fixtures (math, printf, sort and hash order)
   and the whole parity suite re-prove the engine under the runtime it now runs on.
8. **No wall clock or local time across the ABI yet.** The shadow writes no file, so nothing reads
   local time, and no compared value depends on the wall clock; passing them is P5's job, when
   Rust writes the files (TECH_DEBT updated).

> **Sections 4–9 were completed in the P5 pass** ([P5_PLAN.md](../P5_PLAN.md) §1). The committed P4
> report stopped after §3 ("filled in below"). What follows is the P4 evidence as re-run on a clean
> build of the committed tree (`2204a97`, 1.0-dev.17 — P4 plus the user's launcher title fix) by the
> P5 audit, the P4 session's surviving logs (its final CTest run: 12/12 passed, 1 952 s; its
> self-check), and the live evidence the user reported. Where the P4 pass ran something whose
> result was not kept, this report says so instead of reconstructing it.

## 4. Validation results

| # | Requirement | Result |
|---|---|---|
| V1 | C++ engine and existing outputs unchanged | ✅ `git diff da34d26 HEAD -- src/detection` empty; suites 66 tests / 550 expectations; golden replay matches; default `VigilParity` output SHA-256 `BD8432B1…3FDFBB`, the value recorded since P3A |
| V2 | P3 parity holds; digests are twins | ✅ CTest `engine_parity` (corpus 2 912 runs, 1 000 generated `variant`/`summary`/`sinks`/`shadow` lines, 300 marks scripts) passed under the static CRT (P4 session) and again in the audit (493 s) |
| V3 | The shadow as built into the DLL agrees | ✅ `VigilShadow --all --count 1000`: golden 600 frames; corpus 7 scenarios, 4 756 frames; 1 000 generated sessions, 525 982 frames, 535 864 sweep slots, with 2 134 UI marks actions, 300 world changes and 200 session resets — 0 differences, 0 refusals, 0 panics |
| V4 | The shadow can see a difference | ✅ all 8 faults reported with a complete report: 7 on the frame they happened, the one-ulp position 9 frames later (the next 10-tick speed sample: the first point where it reaches an output) |
| V5 | Host behavior | ✅ `shadow_tests` 9 tests, 52 expectations |
| V6 | ABI safety | ✅ `vigil-ffi` tests (4): layout, a frame through the ABI is the frame (NaN payloads, −0, infinities, non-UTF-8), 4 000 hostile frames and broken documents refused, a panic is caught and poisons. Audit: 18 exported functions; every one that does work runs inside `catch_unwind` (the four constants and `vigil_rs_engine_message`, a bounded copy, need none) |
| V7 | Performance | ✅ `VigilShadow --bench --count 200` (measured in the P5 audit on the P4 build): C++ engine 22 µs per frame; shadow work 30 µs average, p50 22 µs, p99 144–153 µs, max 1.4–1.8 ms — within 250 µs average / 1 ms p99. The P4 session's own numbers were not kept |
| V8 | Build and binary | ✅ CI-equivalent build; `--self-check` ok; the DLL carries "(Vigil Rust engine, C ABI 1)"; 4 534 272 bytes; Rust's `std` adds `bcryptprimitives`, `api-ms-win-core-synch-l1-2-0` and `ntdll` imports (TECH_DEBT); no TLS callbacks before or after (P4 session) |
| V9 | Diagnostics | 🟡 the P4 session took Status screenshots (its `shots` folder); the comparison was not written down. The row and the report section exist (code review, `page_status.cpp`) |
| V10 | Gates | ✅ fmt, clippy, `cargo test`, `/W4 /WX`, CTest 12/12, `validate_repo` |
| V11 | Falsification | see §5 |

## 5. Falsification

The P4 pass prepared F31–F39 (P4_PLAN §5) in a sandbox (`fals.ps1` survives in its scratchpad) and
ran them, but the per-fault results were not saved before the session ended; they cannot be quoted
here. What remains proven: the sensitivity mode (V4) is a standing falsification of the shadow
itself — eight faults on both sides, run on every build — and every instrument F31–F39 targeted is
exercised again by P5's falsification of the engine host (docs/RUST_P5_REPORT.md §5: F40–F52 break
the view, the host's mirroring, the marks, the log, the failover and the engine, and each is caught).

## 6. Findings

| # | Finding | Status |
|---|---|---|
| P4-1 | `rust/.cargo/config.toml` (the static CRT) was not committed: a clean checkout fails with NMake, and CI (Visual Studio generator) built `vigil_rs.lib` against the dynamic CRT. The DLL's import table is identical either way (the final link resolves the CRT statically), so the release was unaffected, but CI's `cargo test` proved the CRT fixtures against the runner's `ucrtbase.dll` | Found in the P5 audit; P5 makes CMake refuse `VIGIL_RUST_ENGINE` without the file. The file must be committed |
| P4-2 | This report was committed incomplete | Completed by P5 |
| P4-3 | `.gitattributes`, `rust/.gitignore` untracked | Unchanged (repository policy is the user's) |

## 7. Differences and their classification (RUST_PLAN §6.3)

Offline: none (V3). Live (LIVE_VALIDATION L20): the user ran the checklist sessions on 1.0-dev.16
and dev.17 and reports Engine parity "N frames · no differences" in each (per-session counts not
recorded). No difference report exists, so there is nothing to classify: no expected implementation
difference, no benign difference, no regression.

## 8. Criteria

| Criterion | Result |
|---|---|
| Implementation (P4_PLAN §6.1): `vigil_rs.lib` linked, C ABI versioned and layout-checked, `catch_unwind` everywhere | ✅ V6, V8 |
| The DLL runs the Rust engine in shadow mode and shows the parity counter | ✅ code, V5 |
| The shadow agrees offline and reports every injected difference | ✅ V3, V4 |
| No C++ engine change; P3 parity holds; gates green; docs updated | ✅ V1, V2, V10 (falsification results not kept, §5) |
| **Live exit criterion** (P4_PLAN §6.2): one release with no meaningful live differences, all classified, no unresolved regression | ✅ on the user's report (§7) |

**P4 is complete.**

## 9. State of the migration and next steps

P5 (the engine switch) followed: [P5_PLAN.md](../P5_PLAN.md), [RUST_P5_REPORT.md](RUST_P5_REPORT.md).
