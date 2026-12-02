# The C++ services' frozen results (RUST_PLAN P7A completion)

What the C++ utilities and identity service produced on the generated sessions, recorded from the
last build that had them — **1.0-dev.23 (`31e2d00`)** — before they were removed
([P7A_COMPLETION_PLAN.md](../../../P7A_COMPLETION_PLAN.md) §3.3, [docs/VALIDATION.md](../../../docs/VALIDATION.md) §13).
Every build compares the Rust services with it, as `engine-reference` does for the engine.

| File | Recorded from | Compared by |
|---|---|---|
| `sessions-1000-20261130.txt` | One line per session. `u <n> <lines> <events> <results>`: the utility calls of `VigilServices --generate --count 1000 --seed 20261130` session *n* (the C++ objects through the mirrors; the `act.*` lines left out — their clock is the wall clock, and the activity log is compared live with its Rust twin). `i <n> …`: each quiescent identity session of `VigilServices --switch --count 1000 --seed 20261130` (one counting clock; in that run every quiescent session gave the same stream driven by the C++ service and by the Rust service). `<events>`, `<results>`: FNV-1a 64 over the lines, each followed by a newline | `VigilServices --reference` (CTest `services_mode`): every session regenerated as `Vigil.dll` runs the services (the clients, the driver, the threaded Rust identity service) must give the same events and results |
| `generated-100-20261130.{script,expected,requests}.txt.gz` | The first 100 generated sessions in full: the events (free-running identity interleavings included), the C++ results and the requests the C++ identity service sent | `tools/ci/services_parity.py`: through `vigil-services run` (natively) and `VigilServices --replay` (through the ABI), byte for byte, requests included; their digests must equal the digest lines |
| `identity-50-20261130.{script,expected}.txt.gz` | The first 50 quiescent identity sessions in full | The same; and `services_reference.py diff`, which names the first differing line of a regenerated session |

The baseline run that recorded it: `--generate` 1 000 sessions, 797 635 events, 1 612 requests (888
Mojang, 724 Bordic), 0 differences against the Rust services through the ABI; `--switch` 500 quiescent
sessions also run C++-driven (31 367 lines compared), 0 differences. Frozen: 696 350 utility lines and
31 367 identity lines.

**Never regenerate it silently.** It changes only with an intended, reviewed behavior change of the
services (as the golden expectation), and then describes the Rust services, not the C++ ones. The
recorder is `tools/ci/services_reference.py freeze` over the two runs' outputs.

**A difference.** `VigilServices --reference` prints the session and writes its regenerated stream
(`<work>/regenerated-<u|i>-<n>.{script,expected}.txt`); for a session held in full,
`python tools/ci/services_reference.py diff --reference tests/fixtures/services-reference --kind u
--session <n> --stream <work>/regenerated-u-<n>` names the first differing line.
