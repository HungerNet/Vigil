# Handoff: new checks, a better Reach, clips to share, one sensitivity for all (2026-12-30)

This branch is `dev` at 1b17f7c (1.0-alpha.14, published) plus this file. **Nothing of the plan is built, and it is still being discussed.** Do not merge this file into `dev` or `master`.

The user wants exactly what is below, and nothing else yet. The next session has two cheat clients to test with (the user names them there; this
repository names none, see `docs/TRIED_AGAINST.md`). They come first: **measure what a module looks like from outside, then choose the limit.**

## What was asked, and what is already there

| Asked for | Today | Plan |
|---|---|---|
| Bed Wars building: walled in at once, several clutch blocks in one fall | Nothing | A |
| Instant bed defense | Nothing | A |
| Bridging with a locked or snapping head | `keepy`, `flatscaff`, `legitscaff` look at pace, jumps, and sneaking, never at the head | B |
| Mining: no pause between blocks, tool swapped at once; FastMine | `nuker` looks only at *which* block | C |
| Hits through walls | Nothing; the engine knows no walls between two players | D |
| Knockback displaced by turning away at the hit | Nothing. KillAura's "view back again" (`glanced`, 1.21.11 and later) is the opposite move: onto the victim for the hit, then away | E |
| Fly in 1.8.9 | `fly` runs from 1.21.11 on only: the 1.8.9 reader does not fill `Body::below` | F |
| Sprinting where the game forbids it | `noslow` has it for items in use only | G |
| AimAssist again, blatant values | Measured on 2026-12-26 and left out | H, may end in "no" |
| Mouse sensitivity | Nothing. Measured on 2026-12-30: possible from 1.21.11 on, by the pitch | I |
| A better Reach | One limit for every hit, 3.30 blocks, forgotten after 40 s | L |
| Simulating movement in a copy of the world | Single limits for each kind of movement | M, a prototype first |
| Clips to share | An exported profile already holds the 3D clips. Missing: one clip by itself, and one with the world | J |
| Sensitivity presets | **They exist**: Relaxed, Balanced, Strict, for each check, and for all in the introduction. Missing: one for all later on | K |

## Order

1. Baseline: both clients against the checks of alpha.14, with no change. Some of this may already be caught.
2. K and L: small, and need nothing new from the game.
3. M's prototype, outside of the game, on recordings. It decides how the world is read.
4. The copy of the world near players ("Needed first"). A, B, C, D, F, and M all need it: build it once.
5. A, B, C in 1.8.9. Then D, E, F, G. If M's prototype is good, F and most of G become part of M instead.
6. I, then H. H gets a check only if the bar below is met.
7. J.

One topic for each commit, each with its tests. Not one large change.

## Recordings of honest play

**Who does what** (agreed with the user):
- **The user** sends honest fights: `.vcheck`, and `.vreplay` of the same matches if possible. One set serves H, I, L, and E, and as usual matches also D, F, G, and M.
- **The next session** does the rest on the user's computer, with their mouse and keyboard: both clients, and honest play wherever the game itself sets the
  limit (mining, sprinting, falling, walls, reach). There a script in a game without any client is a fair honest sample.
- **Only a person** can show what quick hands do: god bridging, walling in, covering a bed, changing tools by hotkey. Until there are such recordings,
  A, B, and the tool swap of C stay in beta. Ask for one session of Bed Wars when they are built, not before.
- Mouse and keyboard through screenshots are far too slow for a fight. Use them to set the clients up; let the modules and `tests/real-game`'s driver do the
  moving and hitting. Do not take over the computer while the user is at it.

Of each file the user sends, **ask for each file who in it did not play honestly, and with what.** Whoever is not known to be honest is no honest sample.

| File | Holds | Does not hold |
|---|---|---|
| `.vcheck` (Help > Record now; from 1.21.11 on also Record every match) | What the checks see, exactly: places, turns, swings, hits, items, ping, how far a block is broken | The world's blocks, who placed what |
| `.vreplay` (Settings > Replays > Record whole matches) | The blocks and every change, everybody's places | Exact turns (rounded to 0.01°), how far a block is broken, who hit whom, ping |
| `.vdev` | Every call between Vigil and the game | Not needed here |

| For | Files | What to play | Version |
|---|---|---|---|
| H AimAssist, I sensitivity, E | `.vcheck` | Fights: 200 hits or more for each player, good and average players, close and strafing. H also needs the same with the software | H: both. I: 1.21.11 or later |
| L Reach | `.vcheck` | The same fights, some with a bad connection | Both |
| A, B | Both, of the same match | Bridging in every way, god bridging too, walling in, covering a bed as fast as possible, clutches, ready-made towers | 1.8.9 |
| C | Both, of the same match | Mining with and without good tools, tools changed by hotkey, a bed through its cover | 1.8.9, then newer |
| D | Both, of the same match | Fights around corners, doors, and stairs | Both |
| F, G, M | Both, of the same match | Whole usual matches: jumping, stairs, water, ladders, slime, pushes, pearls | Both |

- **Best recorded by a second player who watches.** In a recording one's own turns and places are not what others see. Where only one records, the others in it count.
- That both can run at once, and how their ticks are brought together, is to be confirmed first (`Head::started_epoch_ms` and the trace's `started`).
- Replays hold names. None of these files goes into the repository.

## Testing with the clients

**Safety**
- They are closed programs from others. Run them under a Windows account or a virtual machine of their own, with nothing signed in there and no
  personal files. If one needs a license, the user signs in; do not ask for the password, and do not work around a license.
- Only on a server of our own, on this computer or in this network. Never on Hypixel or anybody else's server, not for one match.
- Nothing of them goes into the repository: no file, name, picture, or setting to copy. `TRIED_AGAINST.md` tells in words what stays unnoticed.
- Do not take them apart. What others can see of them is all that Vigil can use.

**Setup:** the server, the cheating game, and a second game with Vigil that watches. Vigil judges other players, so the watcher must be somebody else.
`tests/real-game` has the server and the driver (`play_1_8_9.py`, `play.py`), `driver/Relay.java` makes a connection bad.

**For each module:**
1. List the module's real name and settings first. The words in this file are kinds, not their names.
2. Three ways: as delivered, at its most blatant, at its most hidden. At least 20 events each; for fights 40 hits.
3. The same thing by hand by a real person, as fast as they can. A script is no honest player.
4. Both again with a slow connection, one that jumps, and one that freezes (`Relay.java`).
5. Keep a `.vcheck` of each (Help > Record now), named by kind and way. They stay outside of the repository.
6. Write a line for each into `docs/TRIED_AGAINST.md`, those that Vigil misses too.

**The bar for a new check**
- It begins in beta, in every version.
- Zero alerts in all honest recordings, the ones with bad connections as well. Single observations there are written down and explained.
- The blatant way alerts, and the test shows both sides: caught with the cheat, silent without it.
- If honest and cheat overlap, there is no check. Then say so in `TRIED_AGAINST.md`, as for KeepSprint.

## Needed first: a copy of the world near players, and who placed which block

The server tells nobody who placed a block. Today a "placement" is a guess: an arm swing with a block in the hand while looking down (`placement_swing`).
The engine knows no world at all.

- **Read:** the film recorder already copies the world around the user in sections, compares them, and reads at once what is near everybody whose arm moves
  (`film_recorder/mod.rs`, `near`, `follow_blocks`, `differences`). Take that part out of the recorder, so that recorder and checks share one copy. Let it
  run without a recording, only where players are judged. In newer versions the recorder gets packed bytes (`Part::Packed`), unpacked by its own thread.
- **Attribute:** new block, a player within reach whose arm swung in the last ticks with a block in the hand and who looks near it. If two players fit, it
  belongs to **nobody**. Water, sand that falls, generators, and blocks that a map or plugin builds belong to nobody as well.
- **Carry:** a new optional list in the frame, for example `pb` (who, where, tick) and `rb` for blocks that went away. Older `.vcheck` files have none: the
  checks stay silent there, they do not guess.
- **Cost:** measure with `cost.rs` before and after. The recorder took 0.17 ms a tick in a flat test world, and gives reading blocks at most 0.3 ms.
- Leave `placement_swing` as it is, so the old checks do not change. Move them over later, if ever, in a commit of its own.

## The checks

Numbers are where to begin measuring, not limits. Those marked * come from the public settings of another overlay; they are not measured by us.

### A. Building in Bed Wars (1.8.9 first)
- **Walled in:** four sides in 10 ticks*, or three in 6*. By hand three are said to take 12 and more*. Walls that were there before count as a side
  only together with new ones. Look out for: ready-made towers and other items that build by themselves. They place many blocks at once and swing once.
- **Bed defense:** 7 blocks* against a bed within 10 ticks*. The same items, and two teammates who build together, must stay silent.
- **Clutch:** 4 blocks* under the feet in one fall after a hit. One is normal.
- One check "AutoBuild" with three indicators, unless the measurements say that they need different limits.

### B. Bridging by the head
- **Locked:** bridging backwards at 4 blocks a second or more, the head within 5°* for 5 blocks*, no sneaking.
- **Snapping:** turns of 60° and more* in one update, for at least every second block. Others see a turn only every second tick, so count updates.
- **Back to the very same angle:** after each block the head returns to where it was, to the step (1.4°).
- God bridging by hand holds the head very still. That is the honest case to beat: "locked" may be worth nothing without a second sign, such as an angle
  to the block that cannot place it. Have a person who can do it play it.
- As indicators of the scaffold check that fits, or a check "Scaffold (Head)".

### C. Mining
- **No pause:** the game waits 5 ticks after a block before it begins the next one. Two blocks begun without that pause, several times. Blocks that break at
  once (wool with shears, some tools) have no pause: leave them out.
- **FastMine:** the server itself counts the stages that Vigil sees (`Mining::stage`), and as far as we know it accepts a block that is only about 70 %
  done. So look at the stage at which a block goes away, again and again, before looking at the time. That needs no knowledge of tool, Efficiency, or Haste.
  Confirm the 70 % in the game first. Another overlay had to pause such a check because it flagged honest players: be strict, and test bad connections.
- **Tool swapped:** the tool comes on the first crack and is gone within 3 ticks* of the end, equally each time. A hotbar key by hand can do it now and then.
- A check "FastBreak" for the first two. The tool is weak by itself: only as support.

### D. Hits through walls
- For each hit: is every line from the attacker's eye to the victim's body blocked by whole blocks? Try several points of the body, not three.
- The engine has no world, so the reader says it: for pairs within 6 blocks where one swings, `covered` yes or no, kept for the last ticks. The sampler's
  `is_whole` and the reader's counterpart know whole blocks. Its cache holds a block for 20 ticks: too old here, ask anew.
- Never from one hit. At least 4 of the last 8, and with positions of the last ticks as well, because both players are seen late.
- Unknown chunks, glass, slabs, stairs, fences, doors, and blocks placed or broken in the last second: do not count the hit.
- As an indicator of KillAura.

### E. Knockback displaced
- Taken to mean: the view jumps away from the victim at the hit and is back at once, so that the push goes sideways.
- Write it beside `glanced`, the other way round: on the victim before, 60° or more beside them at the hit (90°* is a start), and back at the old view.
  `glanced` itself does not fit, because it wants the view to be beside the victim first. What it has for held-up connections (`catches_up`) can be used.
- Both versions. A view is passed on only every second tick, so about half of the turns may never be seen: count over many hits. Also compare the direction of the victim's push with the view that was seen: a push far to the side of it, again
  and again, shows turns that nobody saw. `velocity.rs` measures pushes already.
- By hand: whoever turns away on purpose keeps turning, or needs longer to come back.

### F. Fly in 1.8.9
- Fill `Body::below` in the 1.8.9 sampler across the whole width of the player (the modern reader does), and `may_fly` from the game mode in the player list.
  Today the sampler gives a `Body` only for those who break a block (`bodies`): it has to come for everybody in a match. Then `fly` can run there, behind the other checks of 1.8.9.
- Add **hanging still**: no movement at all in the air for 12 ticks* or more while turning or hitting. A lost connection hangs in the air too, but neither
  turns nor hits.
- Honest cases: lobbies where people may fly, spectators, launch pads, pearls, ladders, webs, slime, boats, the void, and blocks that only the server knows.

### G. Sprinting where the game forbids it
- **Sneaking:** both flags for longer than 3 ticks. The flags come late. In newer versions Swift Sneak can make sneaking fast enough: confirm.
- **Backwards:** sprinting while moving more than about 100° away from the view, on the ground, not after a push, several times. Test ice and turning quickly.
- **Blindness:** probably invisible for other players. Confirm, and leave it out if so.
- **Water:** allowed in 1.8.9. Newer versions only, if at all.
- Indicators of `noslow`, or a check "Sprint". Not KeepSprint: that was measured, and honest players look the same.

### H. AimAssist, once more
What failed: how closely the view follows. Software 10°, the same hand without it 18° to 22°, good players 11° to 18°. More of that is no use, and
KillAura's "tracking" already covers a view that is glued on. New questions, on blatant settings only:
1. **The same spot:** is the view always at the same place of the body (height and side), while both move? For crystals this told software (57 of 57) from
   hands (one of 11).
2. **Pull:** when the victim crosses the view, does it follow at once and by the same share of the error each time?
3. **Only near:** does it change the moment somebody comes into the module's range or angle?
The user sends recordings of honest aiming (see above). Record the software first. Compare the two groups before writing a check. If the most blatant way is not clearly apart from good players: no check, and say so.

### I. Mouse sensitivity
**Not a module, but a way to recognize one.** A mouse turns the view in steps, whose size comes from the sensitivity: `1.2 * (0.6 * s + 0.2)^3` degrees.
Software that sets the view itself, and does not round to these steps, makes turns that no such mouse can make.

**Measured on 2026-12-30** in 45 minutes of a real 1.21.11 game:
- Direction: 42,870 turns of 226 players, not one finer than 360/256. No use.
- **Height of the view: exact values do arrive now and then.** 26 players had some. All 20 who had enough of them (12 differences or more) fit one step size:
  97 to 100 % of the differences, for numbers drawn at random at most 32 %. Among them 100 %, 50 %, and 125 % sensitivity.
- Nobody knows whether these 20 were all honest. It shows that the step can be read, not that a cheat fails it.

**To do**
- Find out why exact values come (probably the messages that set a place anew), and whether they come on Hypixel and in 26.x.
- Measure both clients. **Those that round to the mouse's steps are not caught**, and at least some do. If both do, there is no check.
- Allow for: changed sensitivity in the game, the spyglass, smooth camera, controllers, being turned by the server, and the end of the scale at 90°.
- 1.8.9: turns come in steps of 1.4° there. Confirm for the height as well, but expect nothing.
- An indicator of KillAura, in beta. It needs `.vcheck` files: `.vreplay` rounds to 0.01°.

### L. Reach
**Why it is not simply "more than 3 blocks":** the attacker hits what their own screen shows, and that is where the victim was some moments ago. Vigil sees both
from a third place, later again. A victim who runs away looks farther than they were for the attacker. So Vigil takes the closest the two were in a small window.
A server can ask each game what it had been shown at that time; Vigil cannot.

**Measured** in the same recording, only hits between other players (430 by 28 attackers), read in the most favorable way as today: **none** was even 0.05 blocks
beyond the allowed reach. The limit is 0.30 beyond. In another real match earlier, 3 of 98 were beyond 0.30, by three players over their own connections.

1. **A limit for each hit.** What can be wrong is how far the victim moved in the time that nobody can know. If the two hardly moved in the last ticks, almost
   nothing can be wrong, and 3.05 to 3.10 is enough. If the victim was thrown or flies, 3.30 or more, or no judgment at all.
2. **Remember longer.** The cheat of the long run had 13 of 141 hits beyond 3.3 and never alerted, because they were minutes apart. Count sure hits (1.) over the
   whole match. Several sure ones are enough, however far apart.
3. **The most over many hits.** Honest players end at 3.00 sharply. Somebody whose farthest hits gather at 3.2 or 3.4 has another end.
4. **Along the view**, instead of to the nearest point of the body: a little farther, and right. A turn is coarse, so allow for 0.7°. Support only: in the
   narrower windows that were tried, this and the exact tick put honest hits beyond the limit (up to 15 of 712).
5. Do **not** narrow the window for everybody: tried, and honest hits then go beyond (5 to 10 of 712 instead of 1).
- Test: 3.1, 3.2, 3.5, and 4 blocks with both clients, both versions, good and bad connections. 3.1 may never be found; say so then.
- 1.8.9 does not say who hit: only hits with one possible attacker count, as today. Places are 1/32 exact there.

## M. Simulating movement (as server anticheats like Grim do)

**Can it be 1:1? The world nearly, the players not.** A server gets every movement message of every player, can ask each game what it has already seen, and sends the
pushes itself. Vigil sees other players 10 to 20 times a second, rounded, late, without their keys, and mostly without the pushes that they get.

**What can work: everything that is possible, instead of the one thing that happened.** From where somebody was, compute every place that vanilla allows after the
next ticks: each combination of keys, sprinting or not, jumping or not, against the real blocks. If they are outside of all of it, again and again, nobody
could have moved so.
- It would replace single limits with one rule: Speed, BHop, Fly, Step, Phase, water, webs, ladders, NoSlow, and part of Velocity and Scaffold.
- It does nothing for KillAura, Reach, AutoClicker, or AimAssist, except for the shared copy of the world (D).
- What is not known widens what is possible: pushes, potions that are not shown, ice, slime, plugins, a late connection. So small cheats stay unnoticed.

**Lag**
- Only the game's thread may ask the game (JNI). It copies what changed, as the recorder does, and nothing else.
- All computing runs on **one** thread of its own, with a queue that has an end. If it falls behind, it leaves players out, and never makes the game wait. More threads
  only if measurements ask for it: computing should be cheap in Rust, reading the world is what costs.
- **A replay must give the same result, always.** So a result belongs to the tick that it was computed for, and enters the engine a fixed number of ticks later. What was
  left out is written into the recording.
- `.vcheck` then needs the blocks too (sections and changes, as in `.vreplay`), or it cannot be replayed.

**Steps, each with a stop**
1. A program outside of the game reads `.vreplay` files and simulates everybody in them. No risk, no lag. **Stop if** honest players leave what is possible
   in more than a very few moments that can be explained.
2. The same for the clients' Speed, Fly, NoSlow, and Step. **Stop if** it finds no more than today's checks.
3. In the game, silent: only written into the log. Measure cost on a full lobby: no more than 0.3 ms a tick on the game's thread.
4. As a check in beta, beside the old ones. The old ones go only when it is better in every line of `TRIED_AGAINST.md`.

1.8.9 first: its movement never changes, and most matches are there. Newer versions each move a little differently.

## J. Clips to share
- **What:** the seconds around one observation as a file of its own, with the world, to be watched in Minecraft.
- **How:** cut a `.vreplay`: the world as it was at the start, then the changes. `film::read` and `Writer` are there. Same format, so `Watch in Minecraft`
  plays it as it is. It needs the same version of Minecraft: say so before it opens.
- **Where:** beside "Watch replay" on an observation, and in Matches. Opening: the same import as for profiles.
- **If whole matches are not recorded** there is no world. Then the button gives the 3D clip alone (decided by the user). Nothing is kept in memory for it.
- **Private from the start:** names become Player1 and so on, as in `share.rs`; chat, signs, and skins stay out. A switch keeps the names.
- A clip comes from a stranger: test cut and damaged files, sizes, and counts. `film.rs` has limits; a fuzz test for the reader belongs to this.
- Only Vigil can open it. A video would reach more people, but is another task. Mention it, do not build it.

## K. One sensitivity for all checks
- A row above the list in Checks: Relaxed, Balanced, Strict for all, "Custom" when they differ. `common_preset` and `apply_preset` exist (`onboarding.rs`, `checks.rs`).
- Checks that the user adjusted by hand: they must not be lost by one click. Ask once, in one short line.
- Every new check gets its three values (`r.preset`).

## Rules that hold here
- New checks go **behind** the others in `checks/mod.rs`, so that each keeps its number.
- What a check says needs: what was seen, what is normal, why it is odd. Short, no lecture, with the Oxford comma. Grey out what does nothing.
- 1.8.9 and newer versions both; say for each check where it runs.
- Write the checks from scratch. Another project's KillAura code comes from one whose license is not known.
- Commits as in the user's CLAUDE.md. No force-push. Push finished work to `dev` when Validate is green, and tell the user. `dev` goes to `master` and a version is
  published only after an explicit yes.
- Look at a difference before recording a reference anew. New checks change: the engine schema and defaults, catalog, settings declarations, `scenarios`,
  `engine-reference`, `runtime-reference`, `pages.json`, `workflows.json`. The recording commands are in `docs/VALIDATION.md`; on Windows they run directly. A
  change of what is asked of the game also raises `BEHAVIOUR` in `vigil-runtime/src/replay.rs`.
- Run integration tests too, not only `--lib`. CI takes about an hour.

## Not asked for, so not now
Stats and cheater tags of the lobby, tracer lines, recording one's own inventory and chests, plugins, and anything else.

## Open for the user
1. Who plays the honest side by hand, above all god bridging and fast bed defense? Without that no check leaves beta.
2. Is step 1 of M wanted before the new checks, as planned here, or after them?
3. Still untested from alpha.14: Auto GG and Auto GLHF on Hypixel, Minemen Club, PvPHQ, and replays in the game on Windows and macOS.
