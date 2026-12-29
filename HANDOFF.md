# Handoff: 1.0-alpha.10 (2026-12-28)

This branch is `dev` at c166b567 plus this file. Nothing is half done. Do not merge this file into `dev` or `master`.

## State

- `dev` = c166b567, version 1.0-alpha.10, **not published**. `master` = 1.0-alpha.9.
- Validate for c166b567: run 52438142553 (it was running when this was written). The run before it (52432601524, a6425e55) failed only
  in `runtime_page_parity`, because the Discord setting's text had changed; the references of that are recorded in c166b567's history.
- Apple silicon (run 52438142535) decides nothing if no Mac was free. If one of its tests failed, find out why first.

## What 1.0-alpha.10 changes

1. **Sounds on Windows** (`vigil-ui/src/sys/wave.rs`): `waveOutOpen(WAVE_MAPPER)` gave error 2 because `wavemapper` was missing from the
   registry's 64-bit `Drivers32`. Vigil now opens the outputs themselves then. Tried on that computer: all packs were measured on its headset.
   The registry there has been repaired since, so the fallback can no longer be tried on it as it was.
2. **Blurry faces** (`vigil-ui/src/gl3.rs`, `sys/modern.rs`): with modern OpenGL the game keeps "no smoothing" in sampler objects, which Vigil
   unbound. It has a sampler of its own now. Shown with `vigil-app-preview --both --core 46`: fails without the change, passes with it.
   Not looked at in the real game yet.
3. **Discord** (`vigil-runtime/src/discord.rs`): a button "Get Vigil" to `releases/latest`. Discord's own documents say that players do not
   see buttons on their own profile. That Discord accepts the button has not been tried against a real Discord: look for
   `discord: accepted` or `discord: not shown` in `vigil.log`.

## Run on the Windows computer

vigil-ui lib tests, clippy for vigil-ui and vigil-runtime, the Discord and declarations tests, page parity in memory (themes 0 and 4; after that only the
two views of Settings > Data were recorded, in all 9 themes), toolkit parity with `--core 32,46` (theme 0), ui_workflows and ui_switch (before the changes
to faces and the button). Not run: the probe game, the other test suites (Validate does those).

## Open

- Several statuses on Discord at once. Known: Modrinth App's status hid Vigil's although Vigil sent its own again every 30 seconds, and with
  Modrinth's off Vigil appears. Discord documents no order and no priority. A friend's entry read "Minecraft with Medal +1", so it does
  hold several. Not known: whether the first app to connect wins, and whether a mod in the same process behaves otherwise.
  To try: with Vigil connected, switch Modrinth's status on again and see which is in front.
- Ideas for the card, none decided: a second button, a line for the member list (`status_display_type`), a small picture with a text, links on the lines.
