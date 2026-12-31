# Release process

For maintainers. How a Vigil version goes from a commit to a published, verifiable download, and
what protects each step.

## 1. Publishing a version

1. On `dev`, set `version` in `version.yaml` (`1.0-dev.N`), replace `description` with what changed since the last
   release, and keep `run: true`. `description` is the GitHub release body; it holds this release only.
2. Push `dev` and wait for Validate; run the probe game's tests on a machine with a graphics card and a JDK
   ([VALIDATION.md](VALIDATION.md)), which GitHub's machines can only report on.
   A job may end as *cancelled* without a step in its log: GitHub had no free computer for it (a Mac, mostly). Then nothing was tested, so it
   counts as not passed: run the workflow again. Two exceptions. When no Intel Mac came, *macOS library and its tests, on the other kind of Mac*
   does the same work; GitHub calls such a run cancelled, but *Validation complete* is green, and that is what decides. *Apple silicon* is a
   workflow of its own that decides nothing when no Mac was free. If one of its tests failed, find out why before the release.
3. When Validate is green on `dev`, merge to `master`. `release.yml` finds that run and publishes its files: what has passed is not tested again. A run that is still going is waited for.
   A commit that changes nothing but `version.yaml` and `README.md` is quicker: everything is built and the files are checked, but the tests that passed
   for the same source are not run again. A run started by hand always does everything.
   Without such a run (the source differs, a required check failed, or the files are older than 14 days) it runs all of Validate first.
   `.github/tested_run.py` says what counts.
4. After publishing, run the live checklist ([VALIDATION.md](VALIDATION.md#after-each-release)).

`run: false` builds and validates without publishing. A version that is already published is
**never** replaced: the gate stops and the run summary says to bump the version.

## 2. Pipeline

```
push to master
   └─ Release
        ├─ Tested already? (tested_run.py: the run on dev that built and tested this source)
        ├─ Validate (validate.yml via workflow_call), only when there is none
        │    lint ── metadata ── build (/WX, suites, golden replay, determinism, Rust gates,
        │                                frozen references, self-check, hash) ── complete
        │                         └─ artifact "vigil-validated": Vigil.exe + selfcheck.json
        │              └─ linux (the library, its tests, the frozen tapes) ── mod: "vigil-mod", the jar with all libraries; "vigil-inject", for Linux and macOS
        ├─ gate: run == true and tag does not exist
        └─ publish (contents: write, only job with write access)
             download artifact → self-check again → same runtime hash and version
             → Vigil-Inject-<version>-windows.exe, -linux, and -macos.dmg + Vigil-Mod-<version>.jar + SHA256SUMS (+ Vigil.update, Vigil-Mod.update, §7) → GitHub release → verify assets and size
```

Pull requests and other branches run Validate only (read-only token). Releases are serialized
(`concurrency: release`).

## 3. What each check prevents

| Risk | Check |
|---|---|
| A broken workflow discovered at release time | `actionlint` on every change |
| A version string that doesn't parse or a missing changelog entry | `validate_repo.py metadata` |
| Broken documentation links | `validate_repo.py links` |
| A compiler warning regression | `VIGIL_WARNINGS_AS_ERRORS=ON` (`/WX`) |
| A behavior change in detection | `cargo test`, golden trace replay, `engine_parity.py` (the C++ engine's frozen outputs); corpus determinism (`vigil-parity` twice) |
| The engine reading global state again | `validate_repo.py engine-globals` |
| A change in what the runtime does in the game | the frozen tapes (`runtime_reference`), `runtime_host_parity`, `runtime_services_parity`; before a release also the probe game (docs/VALIDATION.md) |
| A file format drifting from its committed fixtures | `cargo test` |
| Rust code that is unformatted or has lint warnings | `cargo fmt --check`, `cargo clippy -D warnings` |
| `Vigil.exe` embedding a stale or foreign `Vigil.dll` | self-check (version + build ID of the embedded runtime) and SHA-256 of the embedded runtime == the DLL built in this run |
| A binary not built from the released commit | build ID must start with the SHA of the commit that was tested |
| Publishing something other than what was validated | publish downloads the validated artifact, re-runs the self-check, compares hash, version, and the commit it was built from |
| Leaving tests to a run that did not do them | `tested_run.py --tests`: that run did the tests itself; when in doubt they run |
| Taking an earlier run for a test of this source | `tested_run.py`: the same source, a push to this repository, every required check passed |
| A switch for Discord that does nothing | `validate_repo.py discord` in the gate: `APPLICATION_ID` is set (§8) |
| Overwriting a published version with different bytes | gate refuses an existing tag |
| A release missing its files | `fail_on_unmatched_files` + post-publish asset check |
| A changed release page or a stolen login putting another program on players' computers | installed copies take only what `Vigil.update` names, and it is signed with a key that only the environment `release` holds (§7) |
| An over-privileged token on pull requests | `contents: read` everywhere except the publish job |

## 4. Release files and naming

| File | Purpose |
|---|---|
| `Vigil-Inject-<version>-windows.exe` | **Vigil injection** for Windows: the only file its users run |
| `Vigil-<version>.exe` | The same file once more, for the updates of copies up to 1.0-alpha.3 |
| `Vigil-Mod-<version>.jar` | **Vigil mod**: goes into the folder `mods` of Fabric, NeoForge, or Forge (Windows, Linux, macOS) |
| `Vigil-Inject-<version>-linux` | **Vigil injection** for Linux x64: one program, with the mod's file inside. It installs itself (`~/.local/lib/vigil`) |
| `Vigil-Inject-<version>-macos.dmg` | **Vigil injection** for macOS: a disk image with `Vigil.app` for both kinds of Mac (`tools/make_mac_app.py`), which installs itself. Signed by nobody: macOS asks at its first start |
| `SHA256SUMS` | `sha256  <file>` for each of the files above, verifiable with `Get-FileHash` or `sha256sum -c` |
| `Vigil.update` | What installed copies read: version, size, SHA-256, and news, signed (§7). Only when there is a key |
| `Vigil-Mod.update` | The same for the mod, whose key is in `java/mod/src/vigil/mod/Newer.java` ([DESIGN.md](DESIGN.md)) |

**One version for all.** The injection and the mod carry the same library, and every release publishes them with one number, also when a change
concerns only one of them.

**One pattern for all:** `Vigil-<Inject or Mod>-<version>`, then the system for Vigil Inject, then the kind of file; the release's title is
`Vigil <version>`. Up to 1.0-alpha.3 the file for Windows was `Vigil-<version>.exe`. Copies of those versions fetch exactly that name, so each release
carries it too, and in `SHA256SUMS` before the new name, because they take the version from the first `.exe` there. `Vigil.update` and
`Vigil-Mod.update` keep their names for the same reason. Without the second copy those versions could no longer update themselves.

**Why hyphens**: GitHub replaces spaces in asset names with dots
(`Vigil 1.0-dev.9.exe` would download as `Vigil.1.0-dev.9.exe`), spaces need quoting in shells and
`%20` in links, and underscores read poorly next to version dots. A hyphen is safe everywhere,
sorts by version and reads naturally. Vigil never depends on its own file name (renaming the file is
harmless; the runtime is extracted under its version, not the exe's name).

**Linux and macOS.** One file for Linux, not a Flatpak: from inside its box a program may not ask the Java of another one, which is all that this one does. An AppImage or a
`.deb` would add nothing, since the program needs nothing from the system and puts its own entry among the applications.

## 5. Runtime version protection (what users see)

| Situation | Behavior |
|---|---|
| The runtime inside `Vigil.exe` is from another build (corrupt or tampered download) | Refuses: "This copy of Vigil.exe is damaged … Download it again." |
| `runtime\Vigil-<ver>.dll` exists with different bytes | Rewritten from the embedded copy (verified by SHA-256 and version resource) |
| …and it is locked by a running game | Reused only if it is this exact build; otherwise "Close Lunar Client and start Vigil again" |
| The same version and build already runs in the game | "Vigil is already running" (nothing injected) |
| Another version or build runs in the game | "Restart Lunar Client to update" (nothing injected) |
| A Vigil of 1.0-dev.36 or later could not start in this game before | "Restart Lunar Client" (nothing injected) |
| A second runtime is loaded into the same game anyway (manual injection) | It refuses to start (per-process claim) and tells the launcher why |
| `config.json` written by another version | Unknown keys kept and written back |
| `marks.json` / saved profiles written by a newer format | Read-only / refused with a message; never overwritten |

**Reading a crash log.** Java's `hs_err_pid*.log` names the module and an offset, `Vigil-<version>.dll+0x…`. The symbols
of each CI build are kept for 90 days as the artifact `vigil-symbols` of its run (`vigil_dll.pdb`); with them the offset
is a function. They are not published with the release.

## 6. Version numbers

`version.yaml` is the single source. CMake derives the numeric file version (`1.0.9`) for the
Windows version resource, the full string (`1.0-dev.9`) for the UI, logs, and release, and the build
ID (`<commit>.<UTC configure time>`) stamped into both binaries' version resources (`VigilBuild`).

## 7. The key for updates

An installed Vigil takes a new version only when the release has a `Vigil.update` that is signed with Vigil's own key (ECDSA P-256;
[DESIGN.md](DESIGN.md), "Updates"). It costs nothing and is not a Windows certificate. There is one since 2026-12-25: its public half is `KEY` in
`rust/crates/vigil-launcher/src/update.rs` from 1.0-dev.61 on, and a release without the private half fails. The mod has the same key in `Newer.java`, since 1.0-dev.65. Vigil Inject for Linux and macOS only tells of a new version and opens its
page, whose name it reads from the newest release's `SHA256SUMS`.

How the owner of the repository made it, and makes another one if need be:

1. In Git Bash or any Linux: `openssl ecparam -name prime256v1 -genkey -noout -out private.pem`
2. `python tools/ci/sign_update.py public --key private.pem` prints 128 digits: the public key. It goes into `KEY`, and is no secret.
3. On GitHub: Settings → Environments → New environment, named `release`. *Required reviewers*: yourself. *Deployment branches*: `master` only.
   Add the secret `VIGIL_UPDATE_KEY` with the whole text of `private.pem`.
4. Keep `private.pem` where you keep passwords, and delete the file. Never put it into the repository, a message, or a screenshot.

With a required reviewer each release waits for that click before it is signed and published (`release.yml`, job Publish).

* **The key is lost:** make a new one the same way. Installed copies stay on their version, because they know only the old key; the release notes ask
  people to download the next version by hand.
* **The key was stolen:** the same, at once, and delete the old secret. Until people have the new version, whoever has the key and can also publish on
  the release page could offer them a program.

## 8. The application on Discord

"Show Vigil on Discord" needs an application of Vigil's own there. Its name and icon are what people see; its number is public, and no secret is involved.

1. On <https://discord.com/developers/applications>: *New Application*, named `Vigil`.
2. *General Information*: `assets/brand/vigil-app-icon.png` as the icon, and save.
3. Copy the *Application ID* into `APPLICATION_ID` in `rust/crates/vigil-runtime/src/discord.rs`.

Until then the switch is there and does nothing (`vigil.log` says so), and the gate refuses to publish.
To try another application, start the game with its number in the environment variable `VIGIL_DISCORD_APPLICATION`.
