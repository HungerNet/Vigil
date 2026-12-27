# Files of Vigil's formats

What `rust/crates/vigil-formats` has to read and write, and the arithmetic and order that the engine's results rest on
([docs/VALIDATION.md](../../../docs/VALIDATION.md)). Every build reproduces it byte for byte. Most of it was written by the C++ tools that Vigil had until 1.0-dev.34, the rest by hand.

| Path | What it is |
|---|---|
| `inputs/<kind>/` | Files read as `json`, `trace`, `outcome`, `marks`, `profile` or `config`: real ones, and cases made for every default, limit and refusal |
| `canon/<kind>/<file>` | What reading and writing the input has to give |
| `canon/<kind>/<file>.refused` | Why the input is refused, in the same words |
| `check-catalog.json`, `checks.json`, `checks-modern.json` | What each check declares: names, texts, indicators, what it needs, presets. For 1.8.9 and for newer versions |
| `numbers.txt` | 4 600 numbers and how they are written |
| `math.txt` | `sin`, `pow` and the like, to the last bit |
| `printf.txt` | How the texts of the evidence write numbers |
| `hash-order.txt`, `sort-order.txt` | The orders in which the engine visits players and breaks ties |
| `random.txt` | The random numbers of the tests' generator |
| `divergences.txt` | Inputs that the C++ code read and Vigil refuses on purpose |

The parameters themselves are one level up: `../engine-schema.json`, `../engine-config.default.json` and, for newer versions,
`../engine-config.default-modern.json`.

**A new format or input** gets its result from `vigil-fmt canon`, looked at by hand. Existing files change only with a format, which then gets a new number.
