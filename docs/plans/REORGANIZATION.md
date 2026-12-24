# Step 4: reorganization and clean-up

Status: planned on 2026-12-23. **No file moves before the versions of today, 1.0-dev.42 to .45, are tried by a person**: a fix of a
released version must merge without work. Each part is a commit of its own on `next-tidy`, with every test green, and nothing a player
sees changes in any of them.

## What is in the way today

| What | How much | Whom it costs |
|---|---|---|
| Finished plans in the first folder (`P1_PLAN.md` … `RUST_PLAN.md`) | 23 files between the 6 that matter | Everyone who opens the repository |
| Reports of finished phases in `docs` | 23 of 38 files | The same |
| References to those files, in code and texts | 279 files | Who reads the code: the reason stands elsewhere |
| `vigil-ffi`: Rust that calls Rust through C shapes | 5 300 lines with its tests, 3 200 in one file | Every new value between runtime and engine is written five times |
| Words about "the C++ engine" in the Rust code | 476 | Who reads the code: that engine is gone since 1.0-dev.35 |
| Files that do several things: `players.rs` 2 163 lines, `widgets.rs` 1 698, `engine.rs` 1 546, `runtime.rs` 1 544, `world_render.rs` 1 518 | 5 | Whoever changes them |

## Parts, in this order

| | Part | Proof that nothing changed | Risk |
|---|---|---|---|
| T1 | **Done 2026-12-24**: finished plans and reports to [`docs/history`](../history/README.md), with an index; references follow by a script | Links are checked (`tools/ci`); the built files are the same bytes but for the version | none |
| T2 | **Done 2026-12-24**: comments that name a plan's paragraph or "the C++ engine" say today's reason itself. C++ is named where its results are the contract: orders, arithmetic, number texts, frozen references | A script takes the comments out of every file before and after: the same code in all 189 | none |
| T3 | **Done 2026-12-24**: `vigil-ffi` goes (below) | Tapes, old and new | the largest |
| T4 | **Done 2026-12-24**: the five large files by what they do: a page's parts, a widget's kinds | Pictures of every page, the tapes | small |
| T5 | **Done 2026-12-24**: one wording of suspicion for the chat and the menu (`vigil-app/src/language.rs`); one style of line ends (`.gitattributes`). A branch from before merges with `git merge -X renormalize` | Pictures of every page, the tapes, the frozen chat lines; a commit of only line ends, named in `.git-blame-ignore-revs` | small |
| T6 | The crates into folders `core`, `game`, `platform`, `ui`, `app` | The tests | merges |

**T6 is a question, not a plan.** The crates have good names already, and moving 200 files breaks every open branch and the history of
each file for a nicer list. It is worth it only if Linux and macOS add crates enough that the list is hard to read. Until then `rust/README.md`
shows the same order in a table, for nothing.

## T3: without `vigil-ffi`

The runtime's side makes C structures, `abi.rs` reads them again, and the engine gets its own types. Without C++ on either
side the two halves can hand over the types themselves. What makes it more than deleting: **the frozen tapes hold every call across it**, as bytes.

1. The tape's channel keeps its form: a function that writes the engine's types as the bytes of today (`digest`), used only while a tape records
   or is replayed. All 38 frozen tapes must still replay strictly. If one cannot, the part stops there and is thought over.
2. The runtime calls the engine, the services and the interface directly, one of them at a time, engine last. The failure policy (a panic restarts
   the component once, then stops it) moves with the call: `runtime_failure` plants one at each entry.
3. `vigil-ffi`, its tests and the C layouts go. The tests of behaviour among them (not of layout) move to the crate they test.
4. The cost per frame is measured before and after (`runtime_perf`): it should fall a little. If it rises, something is wrong.

Done: `vigil-runtime/src/parts/` holds one guard for all three, in safe Rust. Any number may look at a part at once and nobody waits: while the interface
reads the engine for a frame, what it asks for may ask the engine too. (The first version of the guard waited for itself there. The tapes did not show it, the pictures did.) All 38 tapes replay strictly (6 842 402 calls), so no new
ones were needed. What was only about C shapes in the tests went with them; the rest is `vigil-runtime/tests/parts.rs`.

## What stays

* C++ habits that decide results: its sorting order, its number formats, `float` where it had `float`. They change only with a reason of their own.
* The frozen tapes and references, byte for byte.
* `tests/jni` in C++: it checks Rust against the JDK's own header.
