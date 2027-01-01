# Checks

How every check of Vigil works: what it measures, with which limits, and how that differs between versions of Minecraft. The numbers are the default settings
(preset **Balanced**) and the constants in `rust/crates/vigil-detection/src/checks`. What each check found when it was tried against cheats and honest play is in
[TRIED_AGAINST.md](TRIED_AGAINST.md).

**Contents:** [Basics](#basics) · [All checks at a glance](#all-checks-at-a-glance) · [Combat](#combat) · [Combat, 1.21.11 and later](#combat-12111-and-later) ·
[Movement](#movement) · [Building and breaking](#building-and-breaking) · [Presets](#presets) · [What stays unnoticed on purpose](#what-stays-unnoticed-on-purpose) ·
[For developers](#for-developers)

## Basics

### What Vigil can see

Vigil sees what the server tells your game about other players, 20 times a second: position, view, swings, held item, hits, and a few states such as sneaking. It never sees
their keys, clicks, or menus. A **tick** is 50 ms.

| | 1.8.9 | 1.21.11 and later |
|---|---|---|
| Positions of others | In steps of 1/32 block, usually every 2nd tick | Exact, usually every 2nd tick |
| Views of others | In steps of 1.4° | In steps of 1.4°, shown in three steps, up to 5 ticks after the hit they belong to |
| Who hit whom | Worked out from swings, distance, and aim | The server says it |
| Reach, eye height, and slowdown | The same for everybody: 3.00 blocks, 1.62 blocks (1.54 sneaking), and 20 % speed while using an item | Read for each player and item |
| Criticals, totems, mace smashes, and explosions | Not told, or not in the game | Told by the server |

### From one observation to an alert

A check has one or more **methods** (called indicators in the menu). When a method finds something, that is one observation with a weight `w` (shown below) and a severity `s`
from 0 to 1. It raises the check's confidence in that player:

```
confidence += (100 − confidence) · (1 − 0.75^(w·s))
confidence halves in every half-life without a new observation
```

| Observations in a row, `s` = 1 | 1st | 2nd | 3rd | 4th |
|---|---:|---:|---:|---:|
| Weight 1.0 | 25 | 44 | 58 | 68 |
| Weight 1.6 | 37 | 60 | 75 | 84 |
| Weight 2.0 | 44 | 68 | 82 | 90 |
| Weight 2.4 | 50 | 75 | 87 | 94 |

Vigil alerts when all of this is true:

* The confidence is at or above the check's **alert** value.
* There were enough observations (**evidence**, usually 3) within the last 60 seconds. For what happens only now and then it is the last **10 minutes**: AutoMace, AutoTotem, AutoAnchor, BreachSwap,
  ShieldBreaker, LungeSwap, AutoPearlCatch, and Throwpot.
* The check's last alert about this player was at least 20 seconds ago.

So one observation never makes an alert. A player's overall suspicion joins all checks: `100 · (1 − Π(1 − cᵢ/100))`.

**Beta** means that a check collects evidence but does not alert, unless "Beta checks" is on. A check leaves Beta in a version once recordings of honest play there stay clean.
In 1.21.11 and later every check is in Beta.

### Methods that count habits

A quick hand can do almost anything once. Many methods therefore only ask how often something happens. They remember the last times, assume how often a very good hand would do it
(`p`), and calculate how likely so many are by chance (binomial distribution). They speak only below a limit such as 0.05 %. In this document that is written as *"from 7 of the last 20 on"*.
With fewer times remembered, a larger share is needed.

AutoMace, AutoAnchor, BreachSwap, LungeSwap, AutoPearlCatch, and HitBoxes still know these times in the next match, after a lobby, and when the player comes back into view. They are kept for the last 128 players of whom
anything is known.

### How a hit is assigned

1. **1.8.9:** a player's hurt animation starts. Candidates swung at most 2 ticks before, are within 6 blocks, and hold no bow, rod, or anything else that is thrown. The one who aims best is taken.
   **1.21.11 and later:** the server names the attacker. With a sword the sweep can hurt bystanders, so whoever stands within 1.7 blocks of the victim and closer to the crosshair counts as a second possible target.
2. Most checks only use hits with exactly one possibility.
3. Vigil waits 3 ticks for late positions. Then it takes the **smallest** distance and the **smallest** aim error over the attacker's frames around the hit and the victim's last 5 ticks.
   In 1.21.11 and later it looks back as far as the attacker's ping needs (up to 24 ticks), and further turns between two received views are filled in.

### When nobody is judged

Movement checks leave a player out for a while after anything that moves people without their own doing:

| After | For |
|---|---|
| Damage | 30 ticks |
| A teleport, a respawn, or a pearl | 20 ticks |
| Riding, or water and lava | 10 ticks |
| Ladders and cobwebs | 6 ticks |
| Ice (speed checks) | 40 ticks |
| Slime (speed checks) | 20 ticks |
| Elytra, riptide, wind charges, and smashes (1.21.11 and later) | 20 ticks |
| Coming into sight | 20 ticks |

Nobody is judged while dead, or for 25 ticks after everybody's positions stopped at once for 4 ticks or longer (server lag). NPCs, bots, and exempt players are never judged.

### Combat rules

How people fight is the server's choice, not the version's. In 1.21.11 and later Vigil therefore knows two sets of rules, chosen by itself or in the settings:

| | 1.8 combat | Modern combat |
|---|---|---|
| Known by | Hypixel, or a server that removed the pause between attacks | Everything else |
| Resting checks | TriggerBot, AutoMace, CrystalAura, BreachSwap, and AutoAnchor | AutoClicker |

1.8.9 always uses 1.8 combat.

## All checks at a glance

| Check | 1.8.9 | 1.21.11 and later | Alert | Evidence | Half-life | Methods (weight) |
|---|---|---|---:|---:|---:|---|
| [KillAura](#killaura) | On | Beta | 70 | 3 | 45 s | Outside view (2.0), multi-target (2.0), snap (0.8), tracking (1.0), back again (1.6, new versions) |
| [Reach](#reach) | On | Beta | 70 | 3 | 40 s | Extended hit (1.0), long hits (2.4), along the view (2.4) |
| [HitFlick](#hitflick) | Beta | Beta | 70 | 3 | 60 s | Away and back (1.6) |
| [AutoClicker](#autoclicker) | On | Beta, 1.8 combat only | 75 | 3 | 60 s | Consistency (1.0), identical intervals (1.4), rate (0.8) |
| [Velocity](#velocity) | On | Beta | 70 | 3 | 45 s | Vertical (1.5), horizontal (1.0), cut short (2.0) |
| [AutoBlock](#autoblock) | On | Beta | 70 | 4 | 40 s | Swing while blocking (1.0), just in time (1.2), equally long (1.2, 1.8.9) |
| [FakeLag](#fakelag) | Beta | Beta | 80 | 3 | 300 s | Eight, 1.0 to 2.0 |
| [Throwpot](#throwpot) | Beta | – | 70 | 3 | 300 s | Unseen potions (2.0) |
| [HitBoxes](#hitboxes) | – | Beta | 75 | 3 | 120 s | Beside the body (1.2) |
| [TriggerBot](#triggerbot) | – | Beta, modern combat only | 70 | 3 | 180 s | Equal pauses (1.6), long row (1.6) |
| [Criticals](#criticals) | – | Beta | 75 | 3 | 120 s | From the ground (1.0) |
| [AutoTotem](#autototem) | – | Beta | 75 | 3 | 90 s | Instant refill (1.0), same time (2.0) |
| [CrystalAura](#crystalaura) | – | Beta, modern combat only | 80 | 4 | 120 s | Not looked at (1.0), too early (1.0), rhythm (1.6), height (1.6), one go (1.6) |
| [AutoAnchor](#autoanchor) | – | Beta, modern combat only | 70 | 3 | 240 s | At once (1.6) |
| [AutoMace](#automace) | – | Beta, modern combat only | 75 | 3 | 240 s | Snap (1.8), after the axe (2.2), equal times (2.4), axe and mace (3.0) |
| [BreachSwap](#breachswap) | – | Beta, modern combat only | 70 | 3 | 240 s | Same moments (1.6) |
| [ShieldBreaker](#shieldbreaker) | – | Beta | 70 | 2 | 240 s | Same moments (2.6), too soon (1.6) |
| [Speed](#speed) | On | Beta | 72 | 3 | 25 s | Sustained (1.0), ground (1.2), burst (0.6) |
| [BHop](#bhop) | On | Beta | 70 | 3 | 30 s | Short air time (1.2), hop speed (1.0), air strafe (1.3), air acceleration (1.0) |
| [NoSlow](#noslow) | On | Beta | 70 | 3 | 30 s | Sprinting (0.8, 1.8.9), speed (1.2) |
| [Fly](#fly) | – | Beta | 70 | 3 | 60 s | Hovering (1.0), on water (1.0), climbing (1.0) |
| [LungeSwap](#lungeswap) | – | Beta | 70 | 3 | 240 s | Equal times (1.6), at once (1.6) |
| [AutoPearlCatch](#autopearlcatch) | – | Beta | 70 | 3 | 240 s | At once (1.6), view (1.6) |
| [Scaffold (Keep-Y)](#scaffold-keep-y) | On | Beta | 72 | 4 | 30 s | Flat jump bridge (1.0) |
| [Scaffold (Flat)](#scaffold-flat) | On | Beta | 72 | 3 | 30 s | Fast flat bridge (1.0) |
| [LegitScaff](#legitscaff) | Beta | Beta | 75 | 3 | 40 s | Edge taps (1.0), always at the edge (2.2) |
| [SafeWalk](#safewalk) | Beta | Beta | 75 | 3 | 120 s | Held at the edge (1.2) |
| [Nuker](#nuker) | Beta | Beta | 75 | 3 | 300 s | Not looked at (1.0), through blocks (1.0) |

## Combat

### KillAura

Finds software that aims or chooses targets.

* **Hit outside view:** at a hit, even the closest aim in the whole latency window was more than **40°** beside the victim's hitbox.
* **Multi-target:** two different players were hit within **3 ticks**, and seen from the attacker they are at least **60°** apart.
* **Snap to target:** the view turned by **45°** or more within 2 ticks, ended within **3°** of the victim's center, and then moved no more than 3° in the next 2 ticks. A hand overshoots or keeps moving.
* **Robotic tracking:** for 20 ticks after a hit, the average aim error stays at or below **1.6°** while the victim crosses the view at **4° per tick** or more, 1.5 to 6 blocks away.
  Perfect aim reads as about 0.7°, because views come in steps of 1.4°.
* **Looks at them for the hit only** (1.21.11 and later): the view is 20° or more beside the victim, comes within 10° of them for the hit (a turn of 15° or more), and is back within **2.5°** of
  where it was, in at most 5 ticks. Its owner sees none of that on their screen. It counts from 6 of the last 20 hits on.

**Versions:** in 1.8.9 a snap is looked for right before the hit. In 1.21.11 and later the turn arrives after the hit, so it is looked for 2 to 5 ticks after it, and left out if the player's connection had just caught up.

### Reach

Finds hits from farther away than Minecraft allows. The distance runs from the eyes to the nearest point of the hitbox.

* **Extended hit:** one hit from more than **3.30 blocks**, after the most favorable reading of the latency window. The margin of 0.30 covers measuring errors. With a ping of 100 ms or more, Vigil also looks at where the
  victim was up to `3 + ping / 50` ticks ago, and takes the smallest distance. Mace smashes are left out: after a long fall or Wind Burst, nobody knows exactly where the two were.
* **Long hits:** finds a small extra reach that a single hit cannot show.
  1. For each delay from 2 to 14 ticks, Vigil measures how well the attacker's view follows the place where the victim was that long ago. The best fit is how late this attacker sees others.
  2. Each hit is measured at that delay. It is long when it is more than **0.1 blocks** beyond the weapon's reach.
  3. The method speaks when **35 %** of the last 40 hits were long (at least 20 hits are needed), and looks again after 6 more hits. Honest players stay below 10 %.

  If several delays fit about as well (within 0.5°), the one with the fewest long hits counts. If the view fits nearly as well without any delay (less than 1.5 times worse), nothing is said: then the victim hardly
  moved, or the connection jumps. Mace smashes are left out.
* **Long hits along the view** (Beta switch only): the way along the attacker's own view to where the victim was for them, which is how the game itself decides whether a hit counts. It is never shorter than the way to the
  nearest point, so it shows a smaller extra reach.
  1. The attacker's delay is found as above. Views and places are also taken between two ticks, and the shortest way counts.
  2. A hit is long when this way is more than **0.2 blocks** beyond the weapon's reach. A view that misses the hitbox says nothing.
  3. It speaks when **35 %** of the last 40 hits were long, on average over all delays that fit (at least 20 hits). Honest players were at 10 % as a rule and at 21 % at most, software at up to 42, 57, and 65 %.

**Versions:** in 1.8.9 the reach is always 3.00 blocks. In 1.21.11 and later it is the weapon's own, for example a spear's, and both limits move with it.

### HitFlick

Finds software that turns the view away for the moment of a hit, so that the knockback goes sideways.

* **Away and back:** the view was within 30° of the opponent, then turned more than **30°** away within 3 ticks, at most 4 ticks before or after the hit, and was back (but for 35 % of the turn) within **4 ticks** (200 ms).
  It counts from **7 of the last 20** hits on (`p` = 7 %, limit 0.05 %). Honest players reached 4 of 20 at most, software 10 to 15.

Left out: hits where the view went to somebody else within 8 blocks, and mace smashes. **Versions:** the same in all.

### AutoClicker

Finds clicking that is too even. Only swings within 6 blocks of an opponent count, without a block in the hand, and only pauses of 6 ticks or less: longer ones are the rhythm of a fight.

* **Timing consistency:** at least **92 %** of the last 30 pauses are the same number of ticks.
* **Identical intervals:** **20** pauses in a row are exactly equal.
* **Rate ceiling:** 40 swings in a row at **18 per second** or more.

Some servers pass on only every second swing, or fewer, so that every fast clicker looks even there. Vigil learns the shortest pause of the session, and the first two methods ignore it.

**Versions:** with modern combat the check rests, because nobody gains from clicking fast there. TriggerBot takes its place.

### Velocity

Finds players who take less knockback than they should. It looks only at victims who stood on the ground, were hit from at most 3.6 blocks with the aim at most 15° beside them, and were not burning, in water, in
a cobweb, or on a ladder.

After a hit Vigil waits for `ping / 50 + 3` ticks (3 to 12, or 6 if the ping is unknown), and then watches 5 more.

* **Vertical knockback:** the victim rose less than **0.12 blocks**. Minecraft lifts by more than 0.6. Not counted under a ceiling.
* **Horizontal knockback:** the victim moved less than **0.15 blocks** away from the attacker, where Minecraft would push at least 0.3. Not counted with a wall behind them.
* **Push cut short:** the push begins as usual and then stops in the air, where no key can stop it. From the first step Vigil calculates the least that Minecraft leaves of it if the victim steers against it as hard as
  possible and hits back. Less than **85 %** of that least counts. One time is half an observation; from 3 of the last 12 pushes on, it is a full one.

Before either of the first two is written down, Vigil waits until 30 ticks after the hit. If the push comes late, it is dropped.

**Versions:**

| | 1.8.9 | 1.21.11 and later |
|---|---|---|
| Expected push | 0.4 blocks per tick, plus 0.5 if the attacker sprints, plus half of the victim's own movement | 0.4, or 0.7 after a sprint hit with 1.8 combat |
| Jump resets | – | Horizontal does not count for a player who jumps just as the push arrives, if the jump and running on explain where they went |
| Shields | – | A shield up within 3 ticks of the hit: not judged (modern combat) |
| Weak knockback on the server | – | Compared with at least 3 others who were hit twice each. If they are moved less too, the limits go down with it |
| Cut short, severity | × 0.6, because positions are rough | Full |
| Cut short, second way | Fell back before **half** of the height that the first step leads to | Fell sooner than any push allows, by 0.03 blocks or more, after 3 of the last 12 pushes and at least half of them |

### AutoBlock

Finds blocking that a hand cannot do.

* **Swing while blocking:** a swing starts after the sword was up for **3 ticks** or longer, and it is still up. Minecraft does not allow that.
* **Raised just in time:** the sword went up at most **4 ticks** before a hit on the player, for **60 %** or more of the last 10 to 30 hits. Blocks right after a hit of their own (within 5 ticks) are habit and do not count.
  Vigil calculates how many hits the same number of blocks would meet by chance, and speaks below 0.03 %. If the sword also goes down after the same time, that adds to it.
* **Every block equally long** (1.8.9): of the last 40 blocks of 3 ticks or longer that no hit cut short, too many lasted exactly as long. That means 20 of 20, 29 of 30, or 37 of 40.

**Versions:** in 1.21.11 and later, a hit with an axe, a mace, or a spear while a shield is up counts as well. Because a bad connection can hide that somebody let go for a moment, a swing is dropped if the block began again before the
news of the last one can have reached the player, or if their connection was held up around it.

### FakeLag

Finds software that holds back what its owner sends or receives. A bad connection does the same, but it does not know when somebody is fighting. So each player is compared with themselves. A fight is time spent moving within
6 blocks of an opponent. Unless noted otherwise, a finding must be less likely than **0.2 %** by chance.

*Movements held back*

* **Only in fights** (1.0): somebody on the move stands still for **5 ticks** or longer and is then where they would have been. Vigil counts this in each fight and compares it with at least 160 ticks right before and after it. It must
  stand out in 2 fights, and in at least half of the last 6. A second way: being cut off for 1.5 s or longer, at least 5 times in 3 of the last 10 fights, and hardly ever elsewhere.
* **Arrives with the hit** (1.3): the player jumps ahead faster than anybody runs (0.42 blocks per tick) in the very tick in which their hit lands, at 4 or more of the last 60 hits.
* **Freezes again and again** (1.4): nothing at all comes from them, no step, turn, or swing, and then everything at once. Either 5 silences of 0.5 s or longer right after each other, together 5 s, about equally long (± 20 %); or 7
  shorter ones (0.3 s or longer), together 8 s, and even more regular.
* **Silent, but not cut off** (1.3): after 1.5 s or more of silence in which the player was hit, no push follows. So the hits had reached their game all along, and only what they sent was held back.

*Pushes held back*

* **Late pushes** (1.8): some pushes arrive at once, and at least 3 others **4 ticks** or more later than usual, while the player's own movements come without a pause.
* **Pushed later on the ground** (2.0): the middle value of 5 to 14 pushes on the ground is at least **1.75 ticks** later than that in the air (below 0.05 % by chance). A connection knows nothing of the ground.
* **Later than their ping** (1.6): over at least a minute and 8 pushes, 9 of 10 come **200 ms** or more later than the highest ping that the server told.

*Hits into the past*

* **Hits where somebody was** (1.4): the victim was last within reach **5 ticks** or more before the player's own delay explains it, at 3 or more of the last 40 hits. The delay is read from how soon hits push the attacker.

**Versions:** the same in all.

### Throwpot

1.8.9 only. Finds software that throws healing potions.

* **Potions that nobody saw:** at least **12** potions in a row were thrown before anybody could see them in the hand, **and** the next thing (another potion, or the old item) follows after the same number of ticks nearly every time: 12 of 12,
  18 of 20, or 26 of 30. A fast hand hides potions too, but is only that even at about 15 of 27.

**Versions:** in 1.21.11 and later a hand is as even as the software, so there is no such check.

## Combat, 1.21.11 and later

These use things that 1.8.9 does not have or does not tell.

### HitBoxes

Finds software that makes opponents wider.

* **Hits beside the body:** at a hit with a sword, an axe, a mace, or a spear, the best aim over the whole latency window was still **4°** or more beside the body. It counts from **11 of the last 30** hits on (`p` = 12 %). In real matches it
  was 2 of 28. Hits from less than 1 block away are left out.

### TriggerBot

Modern combat only. Finds hits in a machine's rhythm. Pauses between two swings count if they are 8 to 30 ticks long, with a sword, an axe, or a mace in the hand and somebody within 4.5 blocks.

* **Equal pauses:** at least **10 of the last 12** pauses are equal to the tick. Players reached 5 of 12, software 12 of 12.
* **Never sooner, never later:** all of the last **36** pauses are within 1 tick of the same length.

How soon somebody hits after the opponent is under the crosshair is not used: a hand that clicks while it aims looks the same.

### Criticals

Finds critical hits without a fall. The server says which hit was critical.

* **Without leaving the ground:** from 10 ticks before to 6 ticks after the hit, the attacker's height changed by less than **0.02 blocks**. The shortest fall that makes a hit critical is 0.08.

Left out: low ceilings, somebody else within 8 blocks of the victim who may have landed the hit, and servers where most others land criticals from the ground too.

### AutoTotem

Finds software that puts the next totem into the hand. It starts when a totem leaves the hand of a player who was just hurt and has 4 health (2 hearts) or less. Both hands are watched. The next totem must come within 100 ticks.

* **Instant refill:** the next totem is there within **3 ticks**, plus the player's ping (at most 200 ms, so 4 ticks more). That must be true for **75 %** of the last 6 refills, and at least 3 are needed.
* **Always after the same time:** for slower refills, of 9 ticks or longer. At least 6 of the last 20 are needed, and too many of them took exactly as long (below 0.2 % by chance).

Not found: software that opens the inventory at a hand's pace. A refill that is slower than the first method allows and quicker than 9 ticks counts for neither, because no recordings of fast
honest refills exist yet.

### CrystalAura

Modern combat only. Finds software that places and blows up end crystals. The server says who hurt whom with an explosion, and Vigil finds the crystal that went away with it.

* **Not looked at:** the best aim in the last 6 ticks was **30°** or more beside the crystal, at 75 % of the last 4 to 8 crystals.
* **Before it was seen:** the crystal was there for a shorter time than **75 %** of the player's ping, at 75 % of the last 4 to 8. The ping is the best of the last 3 minutes, and one tick is added in the player's favor.
* **Every crystal after the same time:** of 10 to 16 crystals in a row, nearly all were there for equally long, and followed each other as evenly (together below 0.1 % by chance).
* **Every crystal at the same height:** the player turned 20° or more to each of 10 to 16 crystals and aimed at the same height of nearly all of them: 10 of 10, or 15 of 16.
* **Block, crystal, and explosion at once:** from the obsidian in the hand to the explosion in at most **4 ticks** plus the ping, from 6 of the last 10 on.

### AutoAnchor

Modern combat only. Finds software that uses respawn anchors.

* **Set down and charged at once:** from the anchor in the hand to the moment when the glowstone after it is gone again, at most **4 ticks** pass. A hand needs five movements for that. It counts from 4 of 4 or 6 of 10 on.

### AutoMace

Modern combat only. Finds software that hits with a mace. How *short* the mace is in the hand is never held against anybody: swapping quickly is a good way to fight. An alert that rests on stun slams is titled **AutoMace (StunSlam)**.

* **Snaps onto the target:** right before a smash, a single turn brings the view **8°** or more closer and ends within 4° of the target. It counts from 4 of 8 or 7 of 24 smashes on. By hand it was 0 of 18.
* **Mace right after the axe** (a stun slam): an axe takes the shield down, and the mace hurts within **1 tick**. It counts from 8 of 8 or 11 of the last 12 on, and at least 75 %. Within the *same* tick 3 of 3 or 5 of 8 are
  enough, because no hand uses two items in one tick. For your own hits Vigil looks for the axe earlier by your ping, because the news of the shield comes that much later.
* **Axe and mace always for equally long** (a stun slam as well): the axe replaces something else, the mace follows it, and **both** times are the same to the tick again and again, each at most 4 ticks. A shield need not go down.
  For 1 tick of axe and 3 of mace it counts from 6 of 6 or 10 of the last 12 on, for 1 and 1 from 8 of 8 or 11 of 12. A cheat client: 10 of 10.

  One tick alone proves nothing: a quick opponent in a real match had the axe out for a single tick 5 times of 7, but at most 3 of their 5 stun slams were alike.
* **Mace always for equally long:** the mace is in the hand for exactly the same time, at most 4 ticks, at least 8 times. The shorter that time, the more often a hand gets it by chance, and the more are needed:

  | Time in the hand | Needed, of the last 24 |
  |---|---|
  | 4 ticks | 18 |
  | 3 ticks | 21 |
  | 2 ticks | 23 |
  | 1 tick | 23 |

### BreachSwap

Modern combat only. Finds software that swaps from the sword to the mace for one hit on the ground.

* **Same moments at every hit:** the time until the swing **and** the time in the hand are both the same to the tick, at 8 of 8 or 11 of the last 12 swaps. Swaps of more than 10 ticks are left out.

### ShieldBreaker

Finds software that swaps to an axe to break a shield.

* **Same moments at every shield:** the time until the shield goes down **and** the time with the axe in the hand are both the same to the tick, at 8 of 8 or 11 of the last 12 shields. By hand it was 3 of 12.
* **The axe comes with the shield:** the axe is in the hand up to 4 ticks before the shield is seen to work, or sooner after it than the ping allows. A shield works 5 ticks after the hand begins to raise it. It counts from 6 of 6 or
  9 of 12 on.

## Movement

### Speed

Finds players who are faster than Minecraft allows. All limits are multiplied by the player's speed attribute and Speed effect. Speeds are measured between received positions, so a connection that catches up does not count.

* **Sustained speed:** more than **0.40 blocks per tick** (8.0 blocks/s) on average over 20 ticks. Sprint-jumping is 0.356. On stairs and slabs the limit is 12 % higher.
* **Ground speed:** more than **0.31** over 12 ticks without leaving the ground or sneaking. Sprinting is 0.281.
* **Burst:** more than **1.0** over 4 ticks with regular positions. From 4.0 on it is a teleport.

The first two are not judged within 20 ticks of a low ceiling.

**Versions:** in 1.21.11 and later, a player must also get **3 ticks** ahead of the limit over the whole way (up to 100 ticks), which a slow connection cannot fake. And if at least 3 others are faster than Minecraft allows, too, it is the server's
doing, and the limit rises to their pace.

### BHop

Finds jumps that Minecraft's physics do not allow. A jump on flat ground lasts 12 ticks and peaks at 1.25 blocks. Not judged: jumps under a ceiling, with Jump Boost, after knockback, or with gaps of more than 4 ticks.

* **Short air time:** landed at the same height (± 0.1) after **8 ticks** or fewer, more than **0.5 blocks** farther on. Getting up from a cushion looks like such a jump, but on the spot.
* **Hop speed:** 3 or more hops with at most 2 ticks on the ground between them, faster than **0.40 blocks per tick** on average.
* **Air strafe:** in the air a player can add only 0.026 blocks per tick, and loses 9 % of their speed each tick. If they gained more sideways speed than that allows (plus **0.06**) and kept 85 % of their speed, it counts.
* **Air acceleration:** the same calculation, for being faster at the end than possible.

**Versions:** in 1.21.11 and later heights are exact. Vigil reads from the height at which tick of a normal jump each position belongs. If the whole jump fits one, its short air time was the connection's doing.

### NoSlow

Finds players who are not slowed while they eat, drink, block, or draw a bow.

* **Sprinting while using** (1.8.9): still sprinting after **8 ticks** of using an item. Normally that ends within 1 or 2.
* **Speed while using:** at least 6 ticks into using it and on the ground, faster than **0.17 blocks per tick** over 4 ticks. Normal is 0.06. The speed from before is allowed to fade (54.6 % is left after each tick).

**Versions:** in 1.21.11 and later players keep sprinting while they use an item, so the first method is off. The limit follows each item's own slowdown, items without one are left out, and the whole way must be longer than a slowed player gets
in that time plus 10 ticks and 0.45 blocks.

### Fly

1.21.11 and later: only there does Vigil know what is below a player's whole width. Not judged: anybody who may fly or could within the last 40 ticks, elytra, riptide, wind charges, knockback, slime, ladders, and gaps of more than
4 ticks.

* **Hovering:** for **24 ticks** nothing below, the height changes by less than 0.5 blocks, and they move at least 2 blocks. Gravity alone is about 20 blocks in that time.
* **Walking on water:** for **20 ticks** only liquid below, the feet within 0.25 blocks of the surface, and at least 2 blocks moved.
* **Climbing a wall:** for 16 ticks nothing below, always rising by at least 0.06 blocks per tick, and without slowing down (less than 0.06 difference). A jump slows down by 0.08 in each tick. Not judged with potion effects.

### LungeSwap

1.21.11 and later. Finds software that takes a spear only for its lunge. Swapping quickly is not held against anybody.

* **Spear always for equally long:** in the hand for exactly the same time, at most 4 ticks. Only lunges after which the item from before is back count, for that is what software does.
  For **1 tick** it takes 8 of 8 or 11 of the last 12, and every 2 lunges more are the next observation: an alert after about 12. Of 20 players who lunged like this 8 to 75 times, the best had 5 of 12, software 8 to 12 of 12.
  For **2 to 4 ticks** the last 24 lunges are compared, and it takes 17 of 17 or 23 of 24: practiced players hold it for exactly 2 ticks at 23 of 39 and 56 of 106 lunges, once at 10 of 12.
* **Swap and lunge at once:** the spear comes and swings in the same tick, and is gone within **2 ticks**, at 8 of 8 or 11 of the last 12 lunges.

### AutoPearlCatch

1.21.11 and later. Finds software that catches an ender pearl with a wind charge.

* **Thrown within one tick:** the pearl or the wind charge is in the hand for a single tick, at 5 of 5 or 8 of the last 10 catches. A hand needs 3 ticks or more.
* **The view jumps up and back:** the view turns up or down by **45°** or more within 2 ticks for the throw, and is back within 2° of where it was in at most 14 ticks, at 3 of 3 or 5 of the last 8 catches.

## Building and breaking

A block counts as placed when the hand swings with a block in it while the player looks down.

### Scaffold (Keep-Y)

* **Flat jump bridge:** during one jump, looking down by **55°** or more, the player places **3 blocks** or more, lands within 0.3 blocks of the starting height, and moves at **0.24 blocks per tick** or faster.

**Versions:** the same in all.

### Scaffold (Flat)

* **Fast flat bridge:** 3 or more blocks in a second, faster than **0.25 blocks per tick** over 16 ticks on the ground, looking down by **65°** or more on average, without sneaking. Walking backwards, as people bridge, is 0.216 at most.

**Versions:** in 1.21.11 and later the player must be on the bridge for at least half of that time: on blocks that were placed in the last second, with only air or liquid under them. Filling a layer, such as a beacon's base, or laying a floor does not count. Replays made before this was recorded show no flat bridges.

### LegitScaff

Finds software that sneaks at the edge of each block for its owner. The player looks down by 70° or more.

* **Edge taps:** **6** sneaks in a row of at most **2 ticks** each, each within 4 ticks of a placed block, and the pauses between them vary by no more than **10 %**.
* **Always right at the edge:** the sneaking begins between 0.12 and 0.32 blocks past the edge, which is just after leaving the block and just before falling. It counts at 15 of 16 blocks, and for more if all 16 lie within 0.13 blocks of each
  other. A shorter way: 10 blocks in a row within 0.16 blocks, with standing up again after the same time (± 1 tick) at 9 of them. People begin too early every few blocks, because beginning too late means falling.

**Versions:** the same in all.

### SafeWalk

Finds software that keeps its owner from walking over an edge without sneaking.

* **Held at the edge:** the player bridges without sneaking and looks down by 60° or more. Each time they get slower than 88 % of walking speed, Vigil looks where. The game stops a sneaking player 0.22 to 0.33 blocks past the edge. If
  **90 %** of the last 14 slower moments are there, something holds them. By chance it is about every fourth.

**Versions:** the same in all.

### Nuker

Finds software that breaks blocks, usually beds, without looking at them. The server shows everybody how far a block is broken.

* **Not looked at:** the block was seen breaking further at least **3 times**, and the view was never closer than **30°** to it. Not counted if the view leapt by **20°** or more in one tick within the first 3 ticks: on a connection that hangs, the block and the turn to the next one arrive at once, and nobody saw the look in between.
* **Through other blocks:** the block was seen breaking at least 3 times while whole blocks covered every side of it.

Left out: blocks more than 8 blocks away, and players in creative mode. **Versions:** the same in all.

## Presets

Every check has a sensitivity. Relaxed raises the alert value by 12 and asks for one more observation; Strict lowers both by as much. Besides that, a preset changes these limits:

| Check | Limit | Relaxed | Balanced | Strict |
|---|---|---:|---:|---:|
| KillAura | View angle | 55° | 40° | 30° |
| | Target separation | 75° | 60° | 45° |
| Reach | Single hit | 3.45 | 3.30 | 3.20 blocks |
| | Share of long hits | 45 % | 35 % | 30 % |
| | Share of long hits along the view | 45 % | 35 % | 30 % |
| AutoClicker | Consistency | 96 % | 92 % | 88 % |
| | Identical intervals | 26 | 20 | 15 |
| Velocity | Rise | 0.07 | 0.12 | 0.18 blocks |
| | Push | 0.08 | 0.15 | 0.22 blocks |
| | Left of a push | 70 % | 85 % | 90 % |
| AutoBlock | Block before a swing | 4 | 3 | 2 ticks |
| | Hits met in time | 75 % | 60 % | 50 % |
| FakeLag | Shortest pause | 7 | 5 | 4 ticks |
| | Late push | 5 | 4 | 3 ticks |
| | Hit into the past | 6 | 5 | 4 ticks |
| Throwpot | Unseen potions | 16 | 12 | 10 |
| HitBoxes | Angle | 6° | 4° | 3.5° |
| TriggerBot | Equal pauses of 12 | 11 | 10 | 9 |
| Criticals | Height | 0.01 | 0.02 | 0.05 blocks |
| AutoTotem | Refill time | 2 | 3 | 4 ticks |
| CrystalAura | Angle | 45° | 30° | 20° |
| | Share of the ping | 60 % | 75 % | 90 % |
| AutoAnchor | Time for both | 3 | 4 | 5 ticks |
| AutoMace | Jump of the view | 12° | 8° | 7° |
| | Equal times | 12 | 8 | 8 |
| BreachSwap, LungeSwap | Equal times | 11 | 8 | 8 |
| ShieldBreaker | Equal times | 10 | 8 | 7 |
| AutoPearlCatch | Fast catches | 8 | 5 | 5 |
| Speed | Sustained | 0.43 | 0.40 | 0.385 blocks/tick |
| | Ground | 0.33 | 0.31 | 0.30 blocks/tick |
| BHop | Short hop | 7 | 8 | 9 ticks |
| | Hop speed | 0.43 | 0.40 | 0.385 blocks/tick |
| NoSlow | Sprinting | 12 | 8 | 6 ticks |
| | Speed | 0.20 | 0.17 | 0.14 blocks/tick |
| Fly | Hovering | 32 | 24 | 18 ticks |
| | On water | 30 | 20 | 14 ticks |
| Scaffold (Keep-Y) | Blocks per jump | 4 | 3 | 2 |
| Scaffold (Flat) | Speed | 0.27 | 0.25 | 0.235 blocks/tick |
| LegitScaff | Taps | 8 | 6 | 5 |
| SafeWalk | Stops at the edge | 95 % | 90 % | 80 % |
| Nuker | Angle | 45° | 30° | 20° |

HitFlick has no limits of its own to change.

## What stays unnoticed on purpose

If honest players look the same, there is no check. A check for these would accuse the wrong people:

* A push that is made a fifth smaller or less, and a delayed push of somebody who is not hit again soon
* Hits less than a quarter of a second into the past, and one single held-back moment
* A connection that is held back evenly all the time: that is a slow connection, whoever slows it down
* A sword that is blocked with a key by hand, and a shield that goes up between hits
* AimAssist: a good hand follows an opponent as closely, and others see a player turn only every second tick
* Opponents made half a block to one and a half blocks wider, and a flick of the view now and then
* Up to five stun slams, however quick: a few in a row can be a quick hand
* Anchors, crystals, and totems that software uses with the pauses of a hand

Still open: ElytraFly, Step, and Phase (as part of Fly), FastEat and FastBow (only possible on servers that run 1.8), attribute swapping, and elytra swaps. They need recordings first.

## For developers

`rust/crates/vigil-detection` is pure Rust without JNI, OpenGL, Windows, or `unsafe`, so the same code runs in the game, in the tests, and in the preview. Files below are in its `src`.

### Pipeline

```
WorldFrame (one per client tick, from vigil-runtime/src/game/sampler.rs)
  └─ Engine::on_frame
       ├─ PlayerTrack::push            history of 200 ticks, edges, air segments
       ├─ Exemptions                   what "When nobody is judged" lists
       ├─ CheckImpl::on_tick           per player, per enabled check
       ├─ CombatResolver               hurt start → CombatEvent, after the settle delay
       │    ├─ CheckImpl::on_combat    judged on the attacker
       │    └─ CheckImpl::on_hit_taken judged on the victim
       ├─ ConfidenceModel              per player and check: gain, decay, evidence gate
       ├─ Detection + Alert            when the gate opens
       └─ Session                      records, timelines, statistics, journal, history
```

| Type | File | Purpose |
|---|---|---|
| `PlayerFrame`, `WorldFrame` | `types.rs` | One tick of one player, and of everybody |
| `Body` | `body.rs` | What newer versions tell besides: reach, eye height, who hurt them, totems, what is below |
| `PlayerTrack` | `track.rs` | History and what is derived from it: speeds, edges, `AirSegment`s, data quality |
| `CombatEvent` | `combat.rs` | Attacker, victim, candidates, smallest reach and aim error, knockback direction |
| `Evidence`, `ConfidenceModel` | `evidence.rs` | One observation with its values and limits, and the model above |
| `Check` | `check.rs` | `CheckBase` (what all share) and `CheckImpl` (what each does) |
| `Habit`, `chance_of` | `checks/habit.rs`, `checks/latency.rs` | Counting habits, and how likely they are by chance |
| `Crowd` | `crowd.rs` | What is usual for everybody else on this server |
| `Game`, `Standing`, `Combat` | `rules.rs` | Which check is on, in Beta, or resting, by version and combat rules |

Each value of an observation is a **measure** (the first one with a limit), an **expectation** (what Minecraft would do), or **context**. From them comes the envelope that the inspector shows as expected and observed. It never changes a severity.

### Settings of every check

Enabled, sensitivity, alert value, evidence, different methods needed (1), half-life, evidence window (60 s, or 10 minutes for what is rare), pause between alerts (20 s), gain (0.25), a switch and a weight for each method, its own limits, sampling (off), and debug output. The debug output writes the raw
numbers of each evaluation to `detections.log`. Balanced always equals the defaults; a test makes sure of it.

### When checks run

A **server profile** says how to tell a lobby, a match, and its end. There are profiles for Hypixel, SMPs, and PvP servers in general, for PvP Club, Minemen Club, Cat PvP, and PvPHQ, and those that players make.

* On an SMP the checks always run.
* On a PvP server, and one that Vigil does not know, they begin with the first hit between two players. On a PvP server they also begin once the player was alone with one other for a second, or with a line such as "Opponent: NAME". An opponent is never taken for a
  teammate there, whatever color the server gives them.
* They end with a change of the world or the server. Where the lobby and the arenas share a world, a match begins with "Match started!" and ends with "Match Results", "Match Complete", "Duel Results", a line that names the winner, or a jump of more than 200 blocks
  (`game/context.rs`). Hits in the 5 seconds after an end start nothing.

### Adding a check

1. Create `src/checks/mycheck.rs` with `use super::prelude::*;`, a struct for its settings and methods, and `pub fn make() -> Check`. `hitflick.rs` is a short example.
2. In `register`, declare methods with `r.indicator(id, name, description, weight)`, settings with `r.float`, `r.int`, or `r.boolean`, and presets with `r.preset(param, relaxed, balanced, strict)`.
3. Implement `on_tick`, `on_combat`, or `on_hit_taken`, and report with `ctx.emit(…)`. The first `V::limited` is what the observation is about. What is remembered of a player comes from `create_state` and is read with `state::<T>(s)`.
4. Register it in `src/checks/mod.rs`, behind the others of its version, and give its reason for Beta in `rules.rs`.
5. Measure honest play first, then choose the limits. Add an honest and a cheating scene under `tests/`, and lines in [TRIED_AGAINST.md](TRIED_AGAINST.md).
6. Describe it here. Record the references anew that change with it ([VALIDATION.md](VALIDATION.md)), after a look at every difference.
