# Services fixtures (RUST_PLAN P6)

What the C++ services compute, written by the C++ harness and read by the Rust tests
([P6_PLAN.md](../../../P6_PLAN.md) §3.5, [docs/VALIDATION.md](../../../docs/VALIDATION.md) §13).

| File | Written from | Read by |
|---|---|---|
| `parsers.txt` | Every text function of `src/utilities` and `src/identity` (`stripFormatting`, `trim`, `matchesWhoTrigger`, `parseJoin`/`parseQuit`, `parseFinalKill`, `parseBedBreak`, `isQuickBuyMenu`, `maxPartySizeFromMode`, `normalizeUuid`/`uuidVersion`, `base64Decode`, `decodeTextures`, `isNickPoolSkin`) on a corpus: hand-written cases, all 256 byte values in every position class of every pattern, generated Hypixel lines and their mutations | `rust/crates/vigil-services/tests/fixtures.rs` |
| `settings.json` | The utilities and identity settings as the registry holds them after `registerSettings` | the same (`settings::document()`) |
| `nick-pool.txt` | The nick-skin pool as the C++ set holds it (count, sorted hashes) | the same |

**Regenerate** (only with an intended, reviewed change of a C++ service or of the corpus):

```powershell
build\Release\VigilServices.exe --write-fixtures tests\fixtures\services
```

Every build checks that the committed files are exactly what it writes (CTest `services_mode`:
`VigilServices --all --fixtures tests\fixtures\services`), and `cargo test` checks the Rust functions
against them.

**The one documented divergence.** `parsers.txt` holds one line on which MSVC's `std::regex` throws
`regex_error` (`error_complexity`) inside `parseBedBreak`: about a thousand `bed #` candidates with no
`destroyed by`, ≈ 19 KB. The C++ result is recorded as `!`; the Rust matcher answers (linearly) and
the test requires it not to panic. Live, the C++ exception would escape to the game (P6_PLAN.md A10,
docs/TECH_DEBT.md); the generated sessions never produce such a line.
