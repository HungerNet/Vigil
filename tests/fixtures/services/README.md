# Inputs and results of the services' small functions

Read by `rust/crates/vigil-services/tests/fixtures.rs`. An intended change of a setting or function changes its file by hand, in the same commit.

| File | What |
|---|---|
| `parsers.txt` | Every function that reads a line of the game (formatting, party, kills, beds, Quick Buy, UUIDs, textures) on hand-written cases, all 256 byte values in every place, generated Hypixel lines and their mutations |
| `settings.json` | The settings of the utilities and the identity tools |
| `nick-pool.txt` | The skins that Hypixel gives nicked players: how many, and their sorted digests |

One line of `parsers.txt` has the result `!`: there the C++ library gave up on a line of 19 KB. The test wants only that the Rust function answers.
