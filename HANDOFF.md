# Handoff: new checks, clips to share, one sensitivity for all (2026-12-30)

This branch is `dev` at 1b17f7c (1.0-alpha.14, published) plus this file. **Nothing of the plan is built.** Do not merge this file into `dev` or `master`.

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
| Mouse sensitivity | Nothing | I, may end in "no" |
| Clips to share | An exported profile already holds the 3D clips. Missing: one clip by itself, and one with the world | J |
| Sensitivity presets | **They exist**: Relaxed, Balanced, Strict, for each check, and for all in the introduction. Missing: one for all later on | K |

## Order

1. Baseline: both clients against the checks of alpha.14, with no change. Some of this may already be caught.
2. K (small, no detection), then the block events that A, B, and C need.
3. A, B, C in 1.8.9. Then D, E, F, G.
4. H and I as measurements only. They get a check only if the bar below is met.
5. J.

One topic for each commit, each with its tests. Not one large change.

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

## Needed first: who placed which block

The server tells nobody who placed a block. Today a "placement" is a guess: an arm swing with a block in the hand while looking down (`placement_swing`).
A and B need the blocks themselves.

- **Read:** the film recorder compares the parts of the world around everybody whose arm moves (`film_recorder/mod.rs`, `near`, `follow_blocks`,
  `differences`). Take that way, but let it run without a recording, only during a match, and only around players that are judged. In newer
  versions the recorder gets packed bytes (`Part::Packed`), so the changes have to be unpacked, or asked for one by one.
- **Attribute:** new block, a player within reach whose arm swung in the last ticks with a block in the hand and who looks near it. If two players fit, it
  belongs to **nobody**. Water, sand that falls, generators, and blocks that a map or plugin builds belong to nobody as well.
- **Carry:** a new optional list in the frame, for example `pb` (who, where, tick) and `rb` for blocks that went away. Older `.vcheck` files have none: the
  checks stay silent there, they do not guess.
- **Cost:** measure with `cost.rs` before and after. The recorder's own budget is 300 µs a tick; this must stay well below it.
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
Record first. Compare the two groups before writing a check. If the most blatant way is not clearly apart from good players: no check, and say so.

### I. Mouse sensitivity
**Not a module, but a way to recognize one.** A mouse turns the view in steps, whose size comes from the sensitivity. Software that sets the view itself
often makes turns that no such step can give. So it would be an indicator of H or KillAura.
- **1.8.9: cannot work.** Turns arrive in steps of 1.4°, far coarser than a mouse's.
- **1.21.11 and later: measure first.** As far as we know, ordinary turns still arrive as coarse as that, and only some position messages carry exact angles.
  Record what the reader gets for five minutes, and count how many angles are no multiple of 360/256. If exact ones are rare or come one by one, stop here.
- Good clients round to the mouse's steps anyway. Zoom, smooth camera, and controllers make honest turns that fit no step.

## J. Clips to share
- **What:** the seconds around one observation as a file of its own, with the world, to be watched in Minecraft.
- **How:** cut a `.vreplay`: the world as it was at the start, then the changes. `film::read` and `Writer` are there. Same format, so `Watch in Minecraft`
  plays it as it is. It needs the same version of Minecraft: say so before it opens.
- **Where:** beside "Watch replay" on an observation, and in Matches. Opening: the same import as for profiles.
- **If whole matches are not recorded** there is no world. Then the button gives the 3D clip alone. Do not record in secret.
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
1. J without recorded matches: is the 3D clip enough, or may Vigil always keep the last minute of the world in memory? (Assumed: the 3D clip is enough.)
2. Who plays the honest side by hand, above all god bridging and fast bed defense? Without that no check leaves beta.
3. Still untested from alpha.14: Auto GG and Auto GLHF on Hypixel, Minemen Club, PvPHQ, and replays in the game on Windows and macOS.
