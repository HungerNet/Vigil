# Services fixtures (RUST_PLAN P6)

What the C++ services computed, written by the C++ harness and read by the Rust tests
([P6_PLAN.md](../../../P6_PLAN.md) §3.5, [docs/VALIDATION.md](../../../docs/VALIDATION.md) §13). Since the
C++ services were removed (P7A completion, [P7A_COMPLETION_PLAN.md](../../../P7A_COMPLETION_PLAN.md)),
`parsers.txt` and `nick-pool.txt` are **frozen**: nothing in C++ can write them any more, and they now
describe the Rust services. `settings.json` is still written by the C++ settings registration.

| File | Written from | Read by |
|---|---|---|
| `parsers.txt` | (frozen, 1.0-dev.23) Every text function of the C++ `src/utilities` and `src/identity` (`stripFormatting`, `trim`, `matchesWhoTrigger`, `parseJoin`/`parseQuit`, `parseFinalKill`, `parseBedBreak`, `isQuickBuyMenu`, `maxPartySizeFromMode`, `normalizeUuid`/`uuidVersion`, `base64Decode`, `decodeTextures`, `isNickPoolSkin`) on a corpus: hand-written cases, all 256 byte values in every position class of every pattern, generated Hypixel lines and their mutations | `rust/crates/vigil-services/tests/fixtures.rs`; the `uuid` lines also by `VigilServices --fixtures` (the UI's C++ helpers `uuidVersion`, `normalizeUuid`) |
| `settings.json` | The utilities and identity settings as the registry holds them after `registerSettings` | the same (`settings::document()`); `VigilServices --fixtures` checks it is what this build registers |
| `nick-pool.txt` | (frozen) The nick-skin pool as the C++ set held it (count, sorted hashes) | the same; the `features` suite observes a nicked player in every pool skin |

**Regenerate** `settings.json` (only with an intended, reviewed change of a setting):

```powershell
build\Release\VigilServices.exe --write-fixtures tests\fixtures\services
```

Every build checks the three files (CTest `services_mode`: `VigilServices --all --fixtures
tests\fixtures\services …`), and `cargo test` checks the Rust functions against them. An intended
change of a Rust text function changes `parsers.txt` by hand in the same reviewed change.

**The one documented divergence.** `parsers.txt` holds one line on which MSVC's `std::regex` threw
`regex_error` (`error_complexity`) inside `parseBedBreak`: about a thousand `bed #` candidates with no
`destroyed by`, ≈ 19 KB. The C++ result is recorded as `!`; the Rust matcher answers (linearly) and
the test requires it not to panic (P6_PLAN.md A10, fixed in P7A; the Rust matcher has decided since).
