# What the services were recorded to do

What the utilities and the identity tools gave on generated sessions ([docs/VALIDATION.md](../../../docs/VALIDATION.md)). Recorded from the C++ services of
1.0-dev.23; the Rust ones give the same since. `vigil-testgen services` writes the same sessions.

| File | What | Compared by |
|---|---|---|
| `sessions-1000-20261130.txt` | One line for each session: `u` for the utilities, `i` for the identity tools, with the number of lines and digests of the events and results | `host_parity.py --mode services` (CTest `runtime_services_parity`) |
| `generated-100-20261130.*.txt.gz` | The first 100 sessions in full: events, results and requests | `services_parity.py` |
| `identity-50-20261130.*.txt.gz` | The first 50 identity sessions in full | the same |

A difference names the first session and event. After a change that was meant the lines are replaced by hand, and the commit says what changed and why.
