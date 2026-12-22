# Detection framework

`rust/crates/vigil-detection` is pure Rust. It has no JNI, OpenGL or Windows dependencies and no `unsafe`, so the
same code runs in the game, in the tests and in the interface's preview. (It was ported from C++ expression for
expression and is still compared with the C++ engine's frozen results: [VALIDATION.md](VALIDATION.md) §9.) The files
named below are in its `src` folder.

## Pipeline

```
WorldFrame (one per client tick, from vigil-runtime/src/game/sampler.rs)
  └─ Engine::on_frame
       ├─ PlayerTrack::push         history ring (200 ticks), edge events, air segments
       ├─ Exemptions                 knockback, teleport, riding, liquid, climbing, web,
       │                             ice, slime, flying, warm-up, dead, nearest opponent
       ├─ CheckImpl::on_tick         per player, per enabled check (optional sampling)
       ├─ CombatResolver             hurt start → attributed CombatEvent (after settle delay)
       │    ├─ CheckImpl::on_combat  judged on the attacker (KillAura, Reach)
       │    └─ CheckImpl::on_hit_taken judged on the victim (Velocity)
       ├─ ConfidenceModel            per (player, check): gain, decay, evidence gate
       ├─ Detection + Alert          when the gate opens
       └─ Session                    records, timelines, confidence history, behavior stats,
                                     journal (JSONL) and cross-session history
```

## Key types

| Type | File | Purpose |
|---|---|---|
| `PlayerFrame` | `types.rs` | One tick of one player: server position (1/32 precision), head yaw, pitch, ground/sprint/sneak/use/block flags, item, swing, hurt time, potions, surface and ceiling blocks |
| `WorldFrame` | `types.rs` | All players for a tick + tick number, skipped ticks, game context |
| `PlayerTrack` | `track.rs` | History + derived signals: windowed velocity, swing/hurt/teleport edges, `AirSegment`s (takeoff, apex, landing, air time, start/end velocity, data gaps, cleanliness) |
| `CombatEvent` | `combat.rs` | Attacker, victim, candidates, certainty, latency-compensated reach, aim outside hitbox, knockback direction |
| `Evidence` | `evidence.rs` | Indicator, weight, severity, contribution, confidence after, summary, reasoning, measured values with limits, target |
| `ConfidenceModel` | `evidence.rs` | Gain with diminishing returns, exponential decay, evidence gate, cooldown |
| `Check` | `check.rs` | What every check shares (`CheckBase`) and its behavior (`CheckImpl`: registers its settings, declares indicators and presets, implements `on_tick` / `on_combat` / `on_hit_taken`) |
| `Session` | `session.rs` | `PlayerRecord`s with evidence, detections, timeline, per-check `CheckRecord`, `BehaviorStats` |

## Behavioral envelopes (1.0-dev.9)

Checks model legitimate play and report deviations from it. Each `EvidenceValue` has a role:
**Measure** (the first one with a limit is what the observation is about), **Expected** (what
vanilla play produces in this player's context) and **Context** (what shaped the expectation:
movement multiplier, ping, data quality). `Engine::emit` derives `Evidence::envelope` from them
(`derive_envelope`): quantity, expected, limit, observed, which side is legitimate, and context.
Every observation sits at or beyond its limit; the inspector shows *expected vs observed* and how
far beyond the limit it was. Envelopes describe evidence; they never change severity or
thresholds.

## User exemptions (1.0-dev.9)

Players the user exempted (Records → Exempt, or a profile's More menu) are tracked and listed but
`Engine::should_analyze` returns false for them, like teammates: no evidence, no detections, no
alerts. Marks are otherwise never read by detection. `Engine::player_state` reports how a listed
player is treated (local, teammate, exempt, judged).

## Confidence model

For an observation with indicator weight `w` (0–3, user-configurable) and severity `s` (0–1):

```
fraction = 1 − (1 − gain)^(w·s)          gain defaults to 0.25
value   += (100 − value) · fraction       diminishing returns toward 100
value   *= 0.5^(Δt / halfLife)            exponential decay between observations
detect  ⇔ value ≥ alertThreshold
          ∧ observations in window ≥ minEvidence
          ∧ distinct indicators in window ≥ minIndicators
          ∧ time since last detection ≥ cooldown
```

A single observation can never produce a detection on its own (the gate), sustained behavior
dominates, and confidence returns to zero when behavior normalizes. Overall player suspicion
combines checks as `100 · (1 − Π(1 − cᵢ/100))`.

## Settings per check

Every check automatically registers:

| Group | Settings |
|---|---|
| General | Enabled, Sensitivity preset (Relaxed / Balanced / Strict / Custom) |
| Confidence | Alert threshold, Evidence required, Distinct indicators, Half-life, Evidence window*, Cooldown*, Gain* |
| Indicators | Per indicator: enabled, weight* |
| Detection | Check-specific thresholds (some advanced*) |
| Sampling | Sampling on/off (off by default, warns when on), interval, radius |
| Debug | Debug output (raw inputs of each evaluation to the Evidence Explorer and `detections.log`) |

\* advanced. Presets only touch settings registered with `preset()`, and **the Balanced value
of every preset equals the default**, so a fresh install reads "Balanced" with nothing marked as
modified (enforced by a unit test). Editing a preset-controlled value switches to Custom.

Global settings registered by the engine: monitoring, contexts (in games, replays/Atlas,
pre-game, lobbies), analyze yourself (calibration), exemption windows, hit-attribution windows,
session journal and player history.

## Hit attribution

1. A victim's `hurtTime` rises → candidate attackers are players who started a swing within
   `swingWindow` ticks, are within `candidateRange` of the victim's hitbox, and do not hold a
   ranged item.
2. The candidate whose aim best explains the hit wins; certainty is 1.0 with a single candidate.
3. After `settleTicks` (late packets), reach is the minimum eye→hitbox distance over attacker
   frames around the hit and victim frames across the `compensationTicks` window. Aim is
   measured the same way. Both are deliberately the most charitable readings.

## Client-side realities encoded

- Server positions are 1/32 block precise → windowed velocities and quantization tolerances.
- Rotations are 1.40625° precise → aim checks never require sub-quantum accuracy.
- Position packets bunch → segment- and window-based analysis instead of single-tick deltas.
- Swing relay is gated server-side → AutoClicker learns the session's relay floor and ignores it.
- `onGround` is the suspect's own claim → movement checks combine it with vertical motion.
- Missing adapter signals (e.g. potions) degrade to conservative limits, never to false positives.

## Adding a check

1. Create `src/checks/mycheck.rs` with `use super::prelude::*;`. It has a struct for the check's parameter ids and
   indicators, and `pub fn make() -> Check`: `CheckBase::new(id, name, category, summary, about)`, its `def_*`
   defaults (alert threshold, half-life, evidence required, …), and `Check::new(base, Box::new(…))`.
   `autoblock.rs` is the shortest example.
2. Implement `CheckImpl` for the struct. In `register`, call `r.indicator(id, name, description, weight)` and
   `r.float` / `r.int` / `r.boolean` with `range(…)` and a tooltip, and
   `r.preset(param, relaxed, balanced, strict)`, where Balanced is the default.
3. Implement `on_tick` and/or `on_combat` / `on_hit_taken`, and report evidence with
   `ctx.emit(subject, indicator, severity, summary, detail, values, target)`. The first `V::limited` value is what
   the observation is about; `V::expected` gives the vanilla expectation. A check that remembers something per
   player returns it from `create_state` and reads it with `state::<T>(s)`.
4. Register it in `src/checks/mod.rs`: `pub mod mycheck;` and `mycheck::make()` in `create_all_checks`. The order
   there is the order in the interface.
5. Add a legitimate and a cheating scenario in a file of their own under `tests/` (`mod common;`, then a `World` with
   `Sim`s, as in `detection.rs`). `detection.rs` itself mirrors the C++ suite test for test, and `test_parity.py`
   refuses a test there under a name the C++ suite did not have.
6. A new check changes what the engine declares, so frozen files change with it, on purpose and in the same pull
   request: `tests/fixtures/engine-schema.json`, `engine-config.default.json`, `formats/check-catalog.json` and
   `formats/checks.json` (`tests/declaration.rs` also counts the parameters), the engine and host references
   (VALIDATION.md §9, §12), and the interface's settings declarations and pages (§15). Run every instrument; each
   names what differs. Review it, and say in each reference's README what changed and why.

The Checks page renders the new check's settings, indicators and evidence without UI code.
