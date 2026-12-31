# Detection framework

`rust/crates/vigil-detection` is pure Rust. It has no JNI, OpenGL or Windows dependencies, and no `unsafe`, so the
same code runs in the game, in the tests, and in the interface's preview. (Every build compares it with what was recorded: [VALIDATION.md](VALIDATION.md).) The files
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
| `PlayerFrame` | `types.rs` | One tick of one player: server position (1/32 precision), head yaw, pitch, ground/sprint/sneak/use/block flags, item, swing, hurt time, potions, surface, and ceiling blocks |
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
4. The shortest of all those distances hides small amounts of reach. So Reach also learns how late each attacker sees others, from
   how their view follows the victim, and measures each hit at that one delay. A single such hit proves nothing; it counts when 35 %
   of the last 40 hits (20 at least) were more than 0.1 blocks too long. Blows with a mace are left out,
   and so is everybody whose view does not tell the delay: the opponent hardly moves, or the connection jumps about.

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
   `Sim`s, as in `detection.rs`).
6. A new check changes what the engine declares, so recorded files change with it, in the same commit: its parameters and texts, the engine and
   host references, the settings, and the pages. [VALIDATION.md](VALIDATION.md) says how each is recorded anew. Run everything first, look at every
   difference, and record only what was meant.

The Checks page renders the new check's settings, indicators, and evidence without UI code.

## Combat rules

How a fight is judged depends on the **server**, not on the version you play. Hypixel lets old and new versions play together, with 1.8's combat. So there
are two sets of rules instead of one for each version of Minecraft, and a setting:

> **Combat rules:** Automatic · 1.8 · Modern

| | With 1.8's rules in a newer game | With modern rules |
|---|---|---|
| Reading the game, drawing, menus | as always in that version | as always |
| Which checks run | 1.8's; none for maces, crystals, and shields | modern ones; none that only fit 1.8, such as AutoClicker as it is |
| Limits for reach, clicks, and knockback | 1.8's | modern ones |
| How players move | the more generous of both versions: nobody can see which one another player uses | the version's own |

* **Automatic** knows Hypixel. Elsewhere it goes by whether the server has taken away the pause between attacks, which 1.8-style servers usually do by
  a very high attack speed. **To be confirmed first**, in a recording from such a server.
* Status says which rules are used and why.
* **Built so far** (since 1.0-dev.53): the setting, Automatic, the line in Status, and that AutoClicker rests under modern rules. The setting is there from
  1.21.11 on; 1.8.9 judges as before. Velocity expects no more than the push of somebody who stands still there, because running adds to it only after the
  whole pause, which nobody else can see. More limits of their own, and what the older or newer version of an opponent changes, come next.
* The same mixture exists in 1.8.9 today: opponents there may use a newer version. So this part improves 1.8.9 as well.

## Servers

Vigil itself knows players, teams (from the scoreboard), fights, and sessions. A **server profile** adds what one server has: how to tell a lobby, a match, and its end; chat; commands; extras. There are Hypixel's, SMP
and PvP (general ones, to which everybody adds addresses), PvP Club (mcpvp.club), Minemen Club (minemen.club), Cat PvP (catpvp.com, catpvp.net), PvPHQ (pvphq.com, pvphq.club), and profiles that players make themselves. Status names the one that is used.

An SMP has no lobbies and no matches: the checks run from the moment one joins. On a server for PvP, and on one that Vigil does not know, they begin with the first hit between two players, because nobody can hit anybody in a lobby;
they end with a change of the world or the server. On a server for PvP they also begin when the player has been alone with one other for a second, and with a line
that names the opponent ("Opponent: NAME", as Cat PvP writes it). An opponent is never taken for a teammate there, whatever color the server gives them.
Some servers keep the lobby and all arenas in one world (Minemen Club does): there a match also begins with "Match started!", and ends with "Match Results", "Match Complete", or "Duel Results", with a line that names a
winner, or when the player is sent more than 200 blocks away at once (`game/context.rs`). The hits of the five seconds after an end start nothing.

## Checks for modern combat

What another player's game can see decides what is possible: positions, turns, and swings 20 times a second; what is held and worn; sounds, effects, and hits.
Not seen: keys, clicks, and menus. A single event never says anything, because the network can put two actions into one tick. What counts is how often and
how evenly it happens.

| Group | Check | What gives it away | Risk of accusing honest players |
|---|---|---|---|
| Blatant | Fly, Jesus, Spider (**one check since 1.0-dev.53**, in beta); ElytraFly, Step, Phase | movement that nothing in the world explains | Low, once wind charges, riptide, boats, levitation, and plugins are known |
| | FastEat, FastBow | done before the item's time is over. A modern server counts that time by itself, so this only works on a server that is a 1.8 | Low |
| Totems | AutoTotem (**since 1.0-dev.53**, in beta) | the next totem is in the hand within a tick or two, every time | Low |
| Crystals | Crystal Aura (**since 1.0-dev.53**, in beta) | blows crystals up without looking there, or sooner than their connection can have shown them. Since 1.0-dev.56 also: turns to one crystal after the other and looks at exactly the same height of each; or each one is gone after the same time, and the next follows as evenly | Low |
| | AutoAnchor (**since 1.0-alpha.4**, in beta) | anchor, glowstone, and explosion within four ticks, again and again. With the pauses of a hand it cannot be told from one | Low |
| Mace | AutoMace (**since 1.0-dev.53**, in beta) | changes to the mace in the tick of the hit and back, at every fall. Since 1.0-dev.55 also: what was held before the mace or a lunging spear is back in the hand within three ticks, blow after blow | Medium |
| | — Stun Slam (**since 1.0-dev.54**, part of AutoMace, in beta) | axe on the shield and the mace after it in 0 or 1 tick, again and again | Medium: skilled players and macros come close; the spread decides |
| | — attribute swapping | the damage of one weapon with the hit of another | Medium: allowed on some servers |
| | BreachSwap (**since 1.0-alpha.4**, in beta) | the mace comes in for a blow with the sword, on the ground, and is in the hand for equally long at 8 of 12 blows | Medium: a legitimate technique; only equal times in a row count |
| Shields | Shield Drain (**since 1.0-dev.55**, part of AutoMace, in beta) | the axe and the mace follow each other within a tick or two, and the item from before is back at once | Medium |
| | ShieldBreaker (**since 1.0-dev.55**, in beta) | the axe is in the hand for one to three ticks when it takes a shield down, every time | Medium: a hand manages it now and then, not in a row |
| | AutoBlock with a shield (**since 1.0-dev.66**, part of AutoBlock) | hits with an axe, a mace, or a spear while the shield is up. With a sword it was seen before. What somebody drops swings the arm too, and is left out | Low: the game does not let anybody do it |
| | AutoShield (**waits for recordings**) | the shield is up right before each hit, and only then. A hit on a shield hurts nobody, so it has to be known some other way | Medium |
| Elytra | Elytra swap (**waits for recordings**: there is none yet in which somebody changes them) | the item is in the hand for the same single tick at every change. The change itself takes one tick for everybody, with a click of the right button | Medium |
| Aim | TriggerBot (**since 1.0-dev.63**, in beta) | the pause between two hits is the same to the tick, every time (a cheat client: 46 of 46; players: at most 5 of 12). How soon it hits after the opponent is under the crosshair cannot be told from a hand | Medium: only blatant settings show it |
| | HitBoxes (**since 1.0-alpha.4**, in beta) | hits with a weapon while the view is 4° or more beside the body, much more often than the one in 14 of real matches. Half a block to one and a half wider stays unnoticed: connections do that too | Medium |
| | AimAssist (**measured on 2026-12-26, left out**) | turns that follow the opponent too smoothly. A good hand follows as closely, and others see a player turn only every second tick | **High** |
| Pearl | AutoPearlCatch (**since 1.0-dev.63**, in beta) | the pearl, or the wind charge that catches it, is in the hand for a single tick, every time (a cheat client's PearlCatch: at 51 of 51; by hand 3 ticks or more) | Medium: a legitimate technique, but no hand is that fast in a row |
| Spear | LungeSwap (**since 1.0-dev.55** in AutoMace, a check of its own since 1.0-dev.63, in beta) | the spear is in the hand for equally long, to the tick, every time | **High**: a legitimate technique. One quick swap says nothing, only many in a row do |

How it is built: 1.8.9 keeps the checks it has. Since 1.0-dev.55 FakeLag, Nuker, and SafeWalk stand behind them, and some of the old ones have one indicator more.
From 1.21.11 on the engine has the new ones behind them, each in beta. AutoTotem watches the other
hand: how long it stays empty after a totem saved somebody, less their latency. Since 1.0-dev.55 also whether it is the same time again and again, however
long. Since 1.0-alpha.4 it watches the main hand too.
AutoMace goes by the server's own word for such a hit, and by how long the mace was seen in the hand around it; it rests where 1.8's combat is used.
Its second indicator is the stun slam: a shield that was up against the attacker goes down while they hold an axe, and their mace hurts within a tick. (The game
tells nobody of that blow, because the victim is protected for half a second then; the shield, the hands, and the victim's health show it.)
Nuker compares the block that somebody breaks with where they look and with what is around it. It is of use with both sets of rules, most of all in
Bed Wars, and since 1.0-dev.55 it works in 1.8.9 too.
Criticals looks whether the attacker's height changed at all around a critical hit, and stays silent where somebody else near the victim fell.
FakeLag counts how often somebody on the move stands still and is then where they would have been. It compares each fight with the time right before and
after it, because a connection changes in the course of a match, and speaks from the second fight on that stands out, or when the last fights together do. In ten minutes of recorded play on Hypixel it happened three times, never
near an opponent; that is little, so it is in beta like the rest.
CrystalAura takes the server's word for who hurt whom with an explosion, and finds the one crystal near them that went away with it. It compares that
crystal with where they looked, and with their latency at its best in the last minutes: nobody hits what they have not been shown yet. Since 1.0-dev.56 it
also looks at the height they aim at. In matches with honest players, a hand that turned by 20° or more was as high as before once in eleven times; software
was so 57 times in 57. How evenly somebody places and breaks says something only over a long row, because fast clicking comes close to it. It says nothing
where nobody was hurt, or where two crystals went away at once.
Fly knows what is under a player's whole width, and who may fly by their game mode; hovering, walking on water, and climbing are three indicators of one check.

Every check starts in Beta: it collects evidence and does not alert, unless "Beta checks" is on. It leaves Beta when recordings of honest play stay clean.

## Checks for 1.8 combat

| Check | What gives it away | Risk |
|---|---|---|
| Criticals (**since 1.0-dev.53**, for newer versions, in beta) | critical hits without having jumped or fallen; only where nobody else near the victim did | Low |
| Breaking beds through blocks (**Nuker, since 1.0-dev.53**, in 1.8.9 since 1.0-dev.55) | the server shows everybody who breaks which block: nobody looks at it, or whole blocks are on every side of it | Low |
| Blink, FakeLag (**since 1.0-dev.53**, in 1.8.9 since 1.0-dev.55) | the position stands still and then jumps, always in fights and never elsewhere; long silences one right after another, all of them about equally long. Since 1.0-dev.56 also: cut off for seconds in fight after fight and never elsewhere, and a silence after which the hits meanwhile push them no more | Medium: bad connections do the same, so each player is compared with themselves outside of fights |
| KnockbackDelay (**since 1.0-dev.55**, part of FakeLag) | some pushes begin late and others at once, or hits on the ground push later than hits in the air. Since 1.0-dev.56 also: every push comes much later than the ping that the server tells | Medium |
| HitFlick (in beta, for all versions) | the view leaves the opponent by more than 30° for the moment of the hit and is back within four ticks, at 7 of the last 20 hits. Not counted where the view went to another player. In 9,560 hits of 222 players nobody honest came above 4 of 20 | Low. A flick now and then stays unnoticed |
| Velocity, the push cut short (**since 1.0-dev.55**, part of Velocity) | the push begins as it should and is gone a moment later, hit after hit. Since 1.0-dev.56 also a push of half its size | Medium. Netherite armor takes up to 40 % off a push by itself, and is reckoned with |
| AutoBlock, the block raised just in time (**since 1.0-dev.55**, part of AutoBlock) | the sword goes up right before the hit arrives, and down after it, every time. Since 1.0-dev.56 also: it is up for exactly as long, block after block | Medium |
| SafeWalk (**since 1.0-dev.55**) | walks to the very edge and stops there without sneaking, again and again | Medium |
| Backtrack (**since 1.0-dev.55**, part of FakeLag) | hits on where the opponent was, more often than the connection explains | **High**: below a quarter of a second it looks like any other connection, and stays unnoticed |
| AimAssist | as above, left out | **High** |

### What stays unnoticed on purpose

Tried in a world of our own on 2026-12-24 against a cheat client that hides itself, and left out, because honest players look the same: a push that is
made only a little smaller (a fifth or less), a delayed push of one that is not hit again soon, hits less than a quarter of a second into the past, a single
held-back moment, and a sword that is blocked with a key by hand. A check for these would accuse the wrong people.

Tried once more on 2026-12-25, with the strongest settings: a connection that is held back evenly is a slow connection, whoever slows it down. In 1.21.11 the
client's FakeLag stops for a fifth of a second two to five times in 1000 ticks; honest players in recorded matches did so two to ten times.

Since 1.21.11 also: software that charges and sets off a respawn anchor with the pauses of a hand, and software that hits an end crystal as soon as it is there. Their keys come at the
same times as those of a practised hand: the glowstone is in the hand for 2 to 4 ticks with software and for 2 to 5 by hand.
