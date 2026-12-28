# What the engine was recorded to do

Every build compares the detection engine with these files, byte for byte ([docs/VALIDATION.md](../../../docs/VALIDATION.md)). They were recorded from
Vigil itself, after 1.0-alpha.4. `vigil-testgen` writes the inputs, the same for the same seed.

| File | What | Compared by |
|---|---|---|
| `corpus-1.8.9.txt.gz` | The fixed scenes: with the defaults, the presets, every parameter moved up and down on its own, and settings changed while they run. A digest of the whole state for each, the full state for the defaults | `engine_parity.py` |
| `corpus-modern.txt.gz` | The same scenes as a newer version of Minecraft | the same |
| `generated-1.8.9.txt.gz`, `generated-modern.txt.gz` | 1000 and 400 generated sessions: a digest, a summary, the files the engine writes, and what it told after every frame | the same |
| `marks.txt.gz` | 100 scripts of random actions on the user's marks | the same |
| `host-sessions.txt` | One line for each of 158 sessions through the runtime's engine host | `host_parity.py` |
| `runtime-outputs.txt` | The same sessions: chat alerts, briefings, highlights and `/vigil` answers after every frame, folded into one line for each | the same |

After a change that was meant, `--record` writes them anew. Look at what differs first, and say in the commit what changed and why.
