# What the checks were tried against

Kinds of cheat module that were switched on in a world of our own, what each check made of them, and honest play beside them. Measured on 2026-12-25 with
the checks of 1.0-dev.56 and their delivered settings (AutoMace and ShieldBreaker: 1.0-dev.59, which no longer go by how short the mace or the axe is in the hand; lines with "Second client": 1.0-alpha.4; lines with "a long run" and those of AutoClicker and AutoShield: 2026-12-27, the checks after 1.0-alpha.5; Reach and HitFlick: 2026-12-30, the checks of 1.0-alpha.15; lines with "stun slam": the checks after 1.0-alpha.15). This list is for whoever works on the checks: Vigil itself does not show it.

* **Alert**: enough for an alert. Checks in beta (all of them in 1.21.11 and newer; HitFlick, LegitScaff, FakeLag, Nuker, SafeWalk, and Throwpot in 1.8.9) alert only if the player switched that on.
* **Evidence**: written down in the player's profile, but too little for an alert.
* **Unnoticed**: nothing was written down. The last column says why.
* For honest play, **Silent** is right and **Wrong** is not.

No cheat client has a name here. Many clients have the same modules, and Vigil only sees how somebody moves and hits. What stays unnoticed is told in
words, never as a setting to copy.

## The modules

| Module | What it does for its owner |
|---|---|
| Velocity | Takes away the push of a hit, all of it or a part. |
| KnockbackDelay | Holds back the push of a hit and lets it come later. |
| FakeLag | Holds back its owner's movements, so that others see them late. |
| Blink | Sends nothing for a while, and then everything at once. |
| BackTrack | Hits opponents where they were a moment ago. |
| BlockHit | Raises the sword between its owner's own hits. |
| Scaffold | Builds the bridge under its owner. |
| SafeWalk | Stops its owner at edges without sneaking. |
| BedBreaker | Breaks beds through the blocks around them. |
| AutoMace | Turns to the target in the last moment, takes the mace for the blow and puts the old item back. |
| SpearLunge | Takes a spear for the lunge and puts the old item back. |
| ShieldBreaker | Takes an axe when a shield is up, and puts the old item back. |
| SilentAim | Turns the view onto the opponent for the hit only; its owner does not see it. |
| Reach | Lets its owner hit from further away. |
| HitFlick | Turns the view away for the moment of a hit, so that the push goes sideways, and back. |
| Throwpot | Takes healing potions, throws them, and puts the old item back. |
| AutoAnchor | Charges respawn anchors and sets them off by itself. |
| CrystalAura | Places crystals and blows them up by itself. |
| AutoTotem | Puts the next totem into the other hand by itself, or into both hands. |
| HitCrystal | At a hit, places obsidian and a crystal and blows it up, in one go. |
| TriggerBot | Hits by itself as soon as an opponent is under the crosshair. |
| HitBoxes | Makes opponents wider, so that hits beside them count. |
| BreachSwap | Takes the mace for the moment of a blow with the sword, and puts the sword back. |
| PearlCatch | Throws an ender pearl and catches it with a wind charge. |

## Looked into, and not built

| Module | What it does for its owner | Why there is no check |
|---|---|---|
| KeepSprint | Keeps its owner's speed when they hit somebody while sprinting; the game takes 40 % of it away. | On the ground honest players are between 0.3 and 1.5 times as fast after such a hit as before it, because they turn, let go, and press again: nothing stands out. In the air it would, but only while nobody hits them back. In about 11 minutes of real matches in 1.8.9 (139 hits) that happened three times, to three players: never often enough to say anything of one of them. (2026-12-25) |
| Throwpot, in 1.21.11 | Takes healing potions, throws them, and puts the old item back. | There is a check in 1.8.9. In 1.21.11 nobody sees the potions in the hand either (at 50 of 52), but a quick hand hides 12 of 16 as well, and whoever holds the key down can hide more. What gives it away in 1.8.9, the next thing after the same time, is missing here: it follows after 2 to 4 ticks (3 at 34 and 38 of 51 and 52), and even with a fixed time and a direct connection after 3 or 4 (30 and 20 of 52). A hand is as even as that. If it scrolls to the potions, everybody sees them. (2026-12-25) |

## Minecraft 1.8.9

### KillAura

| Tried against | How it was set | Result | Observations | Alerts | Seconds | Note |
|---|---|---|---:|---:|---:|---|
| FakeLag | Lags only to keep others at a distance | Alert | 7 | 1 | 72 |  |
| Honest play | A connection that jumps by two fifths of a second | Wrong | 5 | 1 | 36 | Hits arrive with an old view then. Look at how somebody's connection is before you judge. |
| Honest play | A connection that freezes for a second now and then | Wrong | 1 | 0 | 84 |  |

### Reach

| Tried against | How it was set | Result | Observations | Alerts | Seconds | Note |
|---|---|---|---:|---:|---:|---|
| BackTrack | Far back, up to half a second | Evidence | 3 | 0 | 36 |  |
| BackTrack | A little back | Unnoticed | 0 | 0 | 31 | Many honest connections are that slow, and their hits look the same. |
| FakeLag | Lags only to keep others at a distance, for longer | Evidence | 7 | 0 | 144 |  |
| FakeLag | The same delay all the time | Evidence | 2 | 0 | 72 |  |
| Reach | Up to nearly a block farther, six fights | Unnoticed | 1 | 0 | 250 | At most 5 of about 50 hits really came from beyond 3.1 blocks: the two stood closer than that. |
| Honest play | A connection that jumps by two fifths of a second | Wrong | 1 | 0 | 36 |  |
| Honest play | A connection of a quarter of a second that jumps, against somebody who hardly moves | Wrong | 3 | 0 | 42 |  |
| Honest play | The same connection, against somebody who fights back | Wrong | 1 | 0 | 38 |  |
| Honest play | A good connection, against somebody who hardly moves | Silent | 0 | 0 | 45 |  |

### HitFlick

| Tried against | How it was set | Result | Observations | Alerts | Seconds | Note |
|---|---|---|---:|---:|---:|---|
| HitFlick | Far away, at every hit | Alert | 7 | 1 | 40 |  |
| HitFlick | Far away, at two of five hits | Alert | 13 | 2 | 40 |  |
| HitFlick | A little more than 30°, at every hit | Alert | 8 | 1 | 40 |  |
| HitFlick | A little more than 30°, on a slow connection that jumps | Unnoticed | 0 | 0 | 38 | Half of the flicks look smaller than 30° then. |
| HitFlick | Far away, on a slow connection that jumps | Unnoticed | 0 | 0 | 40 | Only 23 hits. KillAura alerted: they hit without looking there. |
| Honest play | A slow connection that jumps | Silent | 0 | 0 | 38 |  |
| Honest play | Real matches with 222 players | Silent | 0 | 0 | | At most 4 of 20 hits looked like it; 7 are needed. |

### Velocity

| Tried against | How it was set | Result | Observations | Alerts | Seconds | Note |
|---|---|---|---:|---:|---:|---|
| Velocity | No push at all | Alert | 22 | 1 | 13 |  |
| Velocity | Lifted, but not pushed back | Alert | 10 | 1 | 15 |  |
| Velocity | The same, at two of five hits | Evidence | 3 | 0 | 31 |  |
| Velocity | Pushed back half as far | Alert | 6 | 1 | 15 |  |
| Velocity | Pushed back a little less | Unnoticed | 0 | 0 | 15 | A step against the push, or a hit taken while running, looks the same. |
| Honest play | A connection that jumps by two fifths of a second | Silent | 0 | 0 | 36 |  |
| Honest play | A connection that jumps by a sixth of a second | Wrong | 1 | 0 | 72 |  |

### AutoBlock

| Tried against | How it was set | Result | Observations | Alerts | Seconds | Note |
|---|---|---|---:|---:|---:|---|
| BlockHit | The sword stays up while hitting | Alert | 32 | 2 | 29 |  |
| BlockHit | The sword goes up when a hit is about to land | Alert | 12 | 1 | 29 |  |
| BlockHit | The sword goes up with a key, by hand | Unnoticed | 0 | 0 | 29 | Good players block like that without any help. |
| Honest play | Blocks by hand between the hits | Silent | 0 | 0 | 31 |  |

### FakeLag

| Tried against | How it was set | Result | Observations | Alerts | Seconds | Note |
|---|---|---|---:|---:|---:|---|
| KnockbackDelay | At every hit, through a long fight | Alert | 16 | 3 | 101 |  |
| KnockbackDelay | A fifth of a second late, at two of five hits | Alert | 4 | 1 | 31 |  |
| KnockbackDelay | At every other hit, in a short fight | Unnoticed | 0 | 0 | 36 | Too few late pushes to tell them from a connection that stutters. |
| KnockbackDelay | At every hit, and no other follows soon | Unnoticed | 0 | 0 | 16 | Every push is late by the same time then, as with a slow connection. |
| FakeLag | Uneven, up to half a second | Alert | 12 | 1 | 72 |  |
| FakeLag | Uneven, up to a quarter of a second | Evidence | 4 | 0 | 72 |  |
| FakeLag | Only to keep others at a distance | Evidence | 3 | 0 | 144 |  |
| FakeLag | The same delay all the time | Unnoticed | 0 | 0 | 72 | That is what a slow connection is. |
| Blink | Silent again and again, for a second or two | Alert | 6 | 1 | 72 |  |
| Blink | Silent again and again, for shorter | Alert | 10 | 1 | 36 |  |
| Blink | Silent for seconds, now and then | Evidence | 1 | 0 | 98 | It counts only while they are hit: a lost connection is silent too. |
| BackTrack | Far back, up to half a second | Unnoticed | 0 | 0 | 36 | Hits on you also carry the delay of your own connection. Reach sees some of them. |
| Honest play | A slow connection | Silent | 0 | 0 | 36 |  |
| Honest play | A connection that freezes for a second now and then | Silent | 0 | 0 | 84 |  |
| Honest play | A connection that is gone for seconds | Silent | 0 | 0 | 91 |  |

### KeepY

| Tried against | How it was set | Result | Observations | Alerts | Seconds | Note |
|---|---|---|---:|---:|---:|---|
| Scaffold | Jumps while it builds | Unnoticed | 0 | 0 | 13 | The bridges of this try were too short to say anything. |

### LegitScaff

| Tried against | How it was set | Result | Observations | Alerts | Seconds | Note |
|---|---|---|---:|---:|---:|---|
| Scaffold | Sneaks at every edge by itself | Alert | 3 | 1 | 13 |  |

### SafeWalk

| Tried against | How it was set | Result | Observations | Alerts | Seconds | Note |
|---|---|---|---:|---:|---:|---|
| SafeWalk | At every edge | Alert | 7 | 1 | 15 |  |

### Nuker

| Tried against | How it was set | Result | Observations | Alerts | Seconds | Note |
|---|---|---|---:|---:|---:|---|
| BedBreaker | A bed under wool | Evidence | 1 | 0 | 6 | One observation for each bed; an alert needs several. |
| Honest play | The cover first, then the bed | Silent | 0 | 0 | 11 |  |

### Throwpot

| Tried against | How it was set | Result | Observations | Alerts | Seconds | Note |
|---|---|---|---:|---:|---:|---|
| Throwpot | As it is delivered, 42 potions | Alert | 7 | 1 | 36 |  |
| Throwpot | As it is delivered, 28 potions | Evidence | 2 | 0 | 27 | It takes about 16 potions in a row, and 8 more for an alert. Tried right beside the server: an uneven connection hides it. |
| Throwpot | Uneven, up to a fifth of a second, 35 potions | Unnoticed | 0 | 0 | 26 | Nobody sees the potions in the hand, but the next thing follows as unevenly as with a hand. |
| Honest play | By hand, a tenth of a second between key and click | Silent | 0 | 0 | 21 | Played with a hand's times by a program. |
| Honest play | By hand, faster than most people can | Silent | 0 | 0 | 44 | Nobody sees these potions in the hand either, but the next thing follows unevenly. |

## Minecraft 1.21.11

### KillAura

| Tried against | How it was set | Result | Observations | Alerts | Seconds | Note |
|---|---|---|---:|---:|---:|---|
| SilentAim | Second client, the view up to 32° beside the opponent | Alert | 10 | 2 | 46 | The view is on them for the hit and back within a quarter of a second. Whoever aims well by themselves gives it nothing to do, and nothing is seen. |
| KillAura | Second client | Not measured | | | | It never hit anybody in our world. |
| Honest play | Real matches with more than 150 players | Silent | 0 | 0 | | |

### Reach

| Tried against | How it was set | Result | Observations | Alerts | Seconds | Note |
|---|---|---|---:|---:|---:|---|
| BackTrack | Far back, up to half a second | Evidence | 7 | 0 | 90 |  |
| BackTrack | A little back | Unnoticed | 0 | 0 | 90 | Many honest connections are that slow, and their hits look the same. |
| BackTrack | Second client, close to half a second | Evidence | 2 | 0 | 46 |  |
| Reach | Second client, two blocks more | Evidence | 2 | 0 | 33 | Hits from 4.2 and 5.1 blocks. |
| Reach | Second client, more than a block farther, a long run | Alert | 27 | 7 | 304 | See below. |
| Reach | Second client, a little farther, a long run | Alert | 7 | 1 | 203 | |
| Honest play | The same fight without a client, a long run | Silent | 0 | 0 | 306 | Played by a program, whose even hits TriggerBot rightly notices. |

Reach has two ways to notice it. A single hit from beyond 3.3 blocks is evidence, and there are few of them, because the two mostly stand closer. Since 1.0-alpha.15
it also learns how late somebody sees others and counts how many of their last 40 hits were too long by that. It does so only where their view tells the delay: against
somebody who hardly moves, or on a connection that jumps about, it stays silent. A longer reach that is seldom used stays unnoticed.

With the Beta switch it also measures along the attacker's view (after 1.0-alpha.15, and only from recordings so far): the first long run went from 27 observations to 34, the second from 7
to 11, and a fight that had shown nothing gave 2. None of the honest recordings changed.

### Velocity

| Tried against | How it was set | Result | Observations | Alerts | Seconds | Note |
|---|---|---|---:|---:|---:|---|
| Velocity | Half the push, in full netherite | Alert | 5 | 1 | 92 |  |
| Velocity | Second client, no push at all | Alert | 8 | 1 | 33 |  |
| Honest play | Full netherite, which takes two fifths of each push | Silent | 0 | 0 | 90 |  |

### FakeLag

| Tried against | How it was set | Result | Observations | Alerts | Seconds | Note |
|---|---|---|---:|---:|---:|---|
| BackTrack | Far back, up to half a second | Alert | 6 | 1 | 90 |  |
| BackTrack | A little back | Unnoticed | 0 | 0 | 90 | Many honest connections are that slow, and their hits look the same. |
| KnockbackDelay | At every hit, through a long fight | Evidence | 3 | 0 | 101 |  |
| KnockbackDelay | At two of five hits | Evidence | 2 | 0 | 81 |  |
| Blink | Silent again and again, for two seconds | Evidence | 2 | 0 | 46 |  |
| Blink | Silent for seconds, in one fight after the other | Evidence | 1 | 0 | 195 | It takes about four fights. |
| FakeLag | Uneven, or only to keep others at a distance | Unnoticed | 0 | 0 | 191 | It stops for a moment, a few times a minute. Honest connections do so as often. |
| BackTrack | Second client, close to half a second | Evidence | 4 | 0 | 46 |  |
| BackTrack | Far back, up to half a second, a long run | Alert | 26 | 4 | 294 | The first word came after about 100 seconds. |
| BackTrack | Second client, close to half a second, a long run | Alert | 35 | 7 | 306 |  |
| BackTrack | Second client, as it is delivered, a long run | Unnoticed | 0 | 0 | 306 | About an eighth of a second back. Many honest connections are that slow. |
| Honest play | The same fight without a client, a long run | Silent | 0 | 0 | 306 | Played by a program, whose even hits TriggerBot rightly notices. |
| FakeLag | Second client, for half a second to a second all the time | Unnoticed | 0 | 0 | 40 | 49 times in 40 seconds nothing came and then everything, but in and out of fights alike and never further than a computer that hangs: a broken connection looks the same. |
| Honest play | A fight by hand | Silent | 0 | 0 | 80 |  |

### LegitScaff

| Tried against | How it was set | Result | Observations | Alerts | Seconds | Note |
|---|---|---|---:|---:|---:|---|
| Scaffold | Sneaks at every edge by itself | Alert | 11 | 1 | 27 |  |

### SafeWalk

| Tried against | How it was set | Result | Observations | Alerts | Seconds | Note |
|---|---|---|---:|---:|---:|---|
| SafeWalk | At every edge | Alert | 6 | 1 | 17 |  |

### Nuker

| Tried against | How it was set | Result | Observations | Alerts | Seconds | Note |
|---|---|---|---:|---:|---:|---|
| BedBreaker | Beds through their cover | Not tried yet | | | | |

### AutoMace

| Tried against | How it was set | Result | Observations | Alerts | Seconds | Note |
|---|---|---|---:|---:|---:|---|
| AutoMace | Fights of a real player, with everything on | Alert | 22 | 8 | 900 |  |
| AutoMace | 21 short duels, one after the other, two to nine blows each, seen by the same player's own Vigil | Alert | 52 | 11 | 2820 | From 1.0-alpha.1 on, which remembers a player from match to match; before, nothing was said. The mace was in the hand for exactly three ticks at 86 of 90 blows. Nothing was said of the 227 others. |
| AutoMace | Slams and Wind Burst in a row, with lunges and seven stun slams in between | Evidence | 1 | 0 | 50 | Five of the seven stun slams were alike to the tick; a longer fight alerts. |
| AutoMace | Against a raised shield, blow after blow | Evidence | 2 | 0 | 34 | A longer fight alerts. |
| AutoMace | Stun slams against a raised shield, a long run | Alert | 10 | 2 | 110 | Said later than before: a quick hand can be as quick a few times. |
| AutoMace | Three stun slams | Unnoticed | 0 | 0 | 25 | Too few to tell a quick hand from a program. |
| AutoMace | Ten stun slams in 34 minutes of matches, with everything on, seen by the same player's own Vigil | Alert | 36 | 8 | 2030 | The axe for one tick and the mace for three, each time. Before, none of them counted. Nothing was said of the 544 others. |
| AutoMace | Single slams, seconds apart | Unnoticed | 0 | 0 | 51 | Too few in a row to tell a practised hand from a program. |
| AutoMace | Second client, seven stun slams | Unnoticed | 0 | 0 | 45 | The axe was already in the hand. From eight on it is said. |
| Honest play | Mace and spear by hand, with every trick | Silent | 0 | 0 | 262 |  |

### LungeSwap

| Tried against | How it was set | Result | Observations | Alerts | Seconds | Note |
|---|---|---|---:|---:|---:|---|
| SpearLunge | Lunges only | Unnoticed | 0 | 0 | 35 | Too few of them. |
| SpearLunge, AutoMace | Both together in duels, seen by the same player's own Vigil | Alert | 14 | 4 | 587 | The spear was in the hand for exactly one tick at 80 of 80 lunges; of two others who lunged, at 5 of 23 and at 1 of 65, and nothing was said of them. Every observation is the spear's: the view came onto the target in small steps, and three axes are too few. |
| SpearLunge | Second client, 12 lunges | Evidence | 2 | 0 | 17 | The lunge comes in the same tick as the spear, which is gone two ticks later. |
| SpearLunge | 40 lunges, a long run | Alert | 18 | 2 | 58 | The spear was in the hand for exactly one tick each time. |
| SpearLunge | Second client, 40 lunges, a long run | Alert | 8 | 2 | 55 | For one tick or two, at random. |
| Honest play | 40 lunges by hand, as fast as it goes, a long run | Silent | 0 | 0 | 66 | Played with a hand's times by a program. |
| Honest play | Mace and spear by hand, with every trick | Silent | 0 | 0 | 262 |  |

After 1.0-alpha.15 a spear that is there for two to four ticks each time needs more lunges: practiced players hold it for exactly two ticks up to 10 of 12 times. Only lunges after which the item from before is back count,
and for exactly one tick 12 of them are enough. The long run with 40 lunges now gives 26 observations and 3 alerts.

### TriggerBot

| Tried against | How it was set | Result | Observations | Alerts | Seconds | Note |
|---|---|---|---:|---:|---:|---|
| TriggerBot | At once, normal randomization, the target always under the crosshair | Alert | 9 | 1 | 30 | 46 of 46 pauses between two hits were 13 ticks long. |
| TriggerBot | At once, its strongest randomization | Unnoticed | 0 | 0 | 35 | Up to 9 of 12 pauses are equal; Strict tells of 9. |
| TriggerBot | At once, the target under the crosshair every two seconds only | Unnoticed | 0 | 0 | 100 | See below. |
| TriggerBot | Second client, at a full cooldown | Alert | 16 | 3 | 90 | Every pause within one tick, 36 in a row and more; it takes about half a minute for the first word. |
| TriggerBot | Second client, as it is delivered | Unnoticed | 0 | 0 | 25 | The pauses differ by up to three ticks, like those of a hand. |
| Honest play | Mace and spear by hand, with every trick | Silent | 0 | 0 | 262 | At most 4 of 12 pauses are equal. |
| Honest play | Four players on a server, each with 13 to 163 hits | Silent | 0 | 0 | 587 | At most 5 of 12. |

What does not work: how soon somebody hits after the target is under the crosshair and in reach. Software did it 0 to 5 ticks later, 47 of 47 times; an honest
player who clicks while turning did so 0 to 4 ticks later, 19 of 19 times. That software never hits at nobody says little as well: an honest player hit 17 times in a row without a miss.

### HitBoxes

| Tried against | How it was set | Result | Observations | Alerts | Seconds | Note |
|---|---|---|---:|---:|---:|---|
| HitBoxes | Second client, three blocks wider | Alert | 9 | 1 | 46 |  |
| HitBoxes | Second client, half a block to one and a half wider | Unnoticed | 0 | 0 | 46 | These hits are 0.2 to 0.35 blocks beside the body, and an honest connection does that too. |
| Honest play | Real matches with more than 150 players | Silent | 0 | 0 | | With a weapon in the hand about one hit of 14 is beside the body, with pearls, wind charges, and fists more. |

### AimAssist

There is no such check, on purpose.

| Tried against | How it was set | Result | Observations | Alerts | Seconds | Note |
|---|---|---|---:|---:|---:|---|
| AimAssist | Its highest speed, on top of a moving mouse, the target running to and fro | Unnoticed | 0 | 0 | 80 | See below. |

What does not work: how closely the view follows the opponent. With the software it strayed by 10° around its place behind the target, without it, with the
same movements of the mouse, by 18° to 22°. Two honest fights had 11° to 18°, so a good hand looks just like it. Others see a player's view only every second tick,
which hides how smooth a turn was.

### AutoPearlCatch

| Tried against | How it was set | Result | Observations | Alerts | Seconds | Note |
|---|---|---|---:|---:|---:|---|
| PearlCatch | In duels, the wind charge at once, seen by the same player's own Vigil | Alert | 21 | 7 | 587 | The pearl was in the hand for exactly one tick at 51 of 51 throws. Nothing was said of the others. |
| PearlCatch | Fights of a real player, with everything on | Alert | 10 | 2 | 900 |  |
| PearlCatch | The wind charge three ticks later, five times | Evidence | 1 | 0 | 15 | The wind charge is there for a single tick instead. More catches alert. |
| PearlCatch | The wind charge three ticks later, with another one in the hand all along | Unnoticed | 0 | 0 | 12 | The pearl is there for four to six ticks, like in a fast hand. |
| PearlCatch | Second client | Alert | 8 | 1 | 45 | The view jumps up and is back within 14 ticks. |
| Honest play | Mace and spear by hand, with every trick | Silent | 0 | 0 | 262 |  |

### BreachSwap

| Tried against | How it was set | Result | Observations | Alerts | Seconds | Note |
|---|---|---|---:|---:|---:|---|
| BreachSwap | Second client | Alert | 5 | 1 | 19 | The mace is in the hand for equally long at every hit. |
| BreachSwap | First client, 40 hits | Alert | 9 | 1 | 31 | For exactly two ticks each time; AutoMace says so too. |

### ShieldBreaker

| Tried against | How it was set | Result | Observations | Alerts | Seconds | Note |
|---|---|---|---:|---:|---:|---|
| ShieldBreaker | At every raised shield, ten in all | Evidence | 1 | 0 | 55 | It is equally quick to the tick; more shields alert. |
| ShieldBreaker | Second client, nine shields | Evidence | 2 | 0 | 54 | The axe is in the hand before others can see the shield. |
| ShieldBreaker | 26 shields, a long run | Alert | 7 | 3 | 141 |  |
| ShieldBreaker | Second client, 26 shields, a long run | Alert | 9 | 3 | 141 |  |
| Honest play | 26 shields by hand, a long run | Silent | 0 | 0 | 141 | Played with a hand's times by a program. |
| Honest play | The axe by hand, as fast as it goes | Silent | 0 | 0 | 65 |  |

### CrystalAura

| Tried against | How it was set | Result | Observations | Alerts | Seconds | Note |
|---|---|---|---:|---:|---:|---|
| CrystalAura | Places and blows up by itself, as fast as it can | Alert | 7 | 1 | 41 |  |
| CrystalAura | Places and blows up by itself, a little slower | Evidence | 3 | 0 | 62 |  |
| CrystalAura | Only helps its owner with the crystals | Unnoticed | 0 | 0 | 31 | A practised hand is as quick. |
| CrystalAura | Second client | Alert | 10 | 1 | 31 |  |
| HitCrystal | Second client, key held down | Alert | 15 | 2 | 46 | Obsidian, crystal, and explosion within four ticks. |

### AutoAnchor

| Tried against | How it was set | Result | Observations | Alerts | Seconds | Note |
|---|---|---|---:|---:|---:|---|
| AutoAnchor | Second client, key held down | Alert | 14 | 3 | 97 | Anchor, glowstone, and explosion within four ticks. |
| AutoAnchor | Second client, items changed for the server only | Unnoticed | 0 | 0 | 111 | Nobody ever sees the anchor or the glowstone in the hand. |
| AutoAnchor | Charges and sets off respawn anchors, with the pauses of a hand | Unnoticed | 0 | 0 | 27 | Its keys come at the same times as those of a practised hand. |

### AutoTotem

| Tried against | How it was set | Result | Observations | Alerts | Seconds | Note |
|---|---|---|---:|---:|---:|---|
| AutoTotem | The next totem at once | Alert | 6 | 1 | 28 |  |
| AutoTotem | Second client | Alert | 11 | 1 | 28 |  |
| AutoTotem | Opens the inventory for it and takes its time | Unnoticed | 0 | 0 | 39 | The next totem was there after 10 to 16 ticks. Honest players took 14 and more, and their view stands still in the inventory just the same. |

### AutoClicker

There is no such check on servers with modern combat, on purpose.

| Tried against | How it was set | Result | Observations | Alerts | Seconds | Note |
|---|---|---|---:|---:|---:|---|
| AutoClicker | Second client, as it is delivered | Unnoticed | 0 | 0 | 38 | See below. |

What does not work: the clicks themselves. Others see an arm that begins to swing again only when the last swing is halfway over: 159 times, 4 to 8 ticks apart, unevenly. Whoever clicks quickly by hand looks the
same. Software that waits for the weapon instead is found by its even pauses: that is TriggerBot.

### AutoShield

There is no such check, on purpose.

| Tried against | How it was set | Result | Observations | Alerts | Seconds | Note |
|---|---|---|---:|---:|---:|---|
| AutoShield | Second client, as it is delivered, in a fight | Unnoticed | 0 | 0 | 101 | See below. |

What does not work: when the shield goes up and down. After a hit the module raised it 0 to 12 ticks later, and hit again 1 to 13 ticks after lowering it, with no time that stands out enough. Eleven real players
did so 1 to 24 ticks later, spread as widely. The module holds it for a tick or two more often than they do (57 of 135 times; the closest of them 7 of 21), which is too close.

## After a try

Add a line for each way in which a module was set up, also where nothing was found, and honest play that looks like it. After a change to a check, measure
the lines of that check again: a result belongs to the checks it was measured with.
