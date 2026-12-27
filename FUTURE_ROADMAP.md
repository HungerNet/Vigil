# After the current roadmap

What comes once the steps of [ROADMAP.md](ROADMAP.md) are done. Agreed in outline on 2026-12-24. What is begun is on a branch of its own and
comes after the current roadmap.

| # | Part | Needs |
|---|---|---|
| 1 | Combat rules: Automatic, 1.8 or Modern | begun, since 1.0-dev.53; its limits need recorded matches (below) |
| 2 | Vigil for every server; Hypixel as one server profile | 1; begun, since 1.0-dev.54 |
| 3 | Better evidence for the checks there are | 1; who hit whom: since 1.0-dev.53 |
| 4 | New checks for modern combat | 1, 3; begun, since 1.0-dev.53 |
| 5 | New checks for 1.8 combat | 3 |
| 6 | No text is cut off without a way to read it | since 1.0-dev.51 |

## 1. Combat rules

How a fight is judged depends on the **server**, not on the version you play. Hypixel lets old and new versions play together, with 1.8's combat. So there
are two sets of rules instead of one for each version of Minecraft, and a setting:

> **Combat rules:** Automatic · 1.8 · Modern

| | With 1.8's rules in a newer game | With modern rules |
|---|---|---|
| Reading the game, drawing, menus | as always in that version | as always |
| Which checks run | 1.8's; none for maces, crystals and shields | modern ones; none that only fit 1.8, such as AutoClicker as it is |
| Limits for reach, clicks and knockback | 1.8's | modern ones |
| How players move | the more generous of both versions: nobody can see which one another player uses | the version's own |

* **Automatic** knows Hypixel. Elsewhere it goes by whether the server has taken away the pause between attacks, which 1.8-style servers usually do by
  a very high attack speed. **To be confirmed first**, in a recording from such a server.
* Status says which rules are used and why.
* **Built so far** (since 1.0-dev.53): the setting, Automatic, the line in Status, and that AutoClicker rests under modern rules. The setting is there from
  1.21.11 on; 1.8.9 judges as before. Velocity expects no more than the push of somebody who stands still there, because running adds to it only after the
  whole pause, which nobody else can see. More limits of their own, and what the older or newer version of an opponent changes, come next.
* The same mixture exists in 1.8.9 today: opponents there may use a newer version. So this part improves 1.8.9 as well.

**Modern Hypixel stays, in beta.** In that mode the checks collect evidence and do not alert. Three to five recorded matches decide: if honest players stay
clean, the checks are switched on; if not and it cannot be corrected, modern Hypixel is dropped. So far one match was played there (26.4.1), and it looked good.

## 2. Every server

* **Vigil itself** knows players, teams (from the scoreboard), fights and sessions. A session ends when you change the world or the server, where no match is known.
* **A server profile** adds what one server has: how to tell a lobby, a match and its end; teams; chat; commands; extras. The first one is Hypixel's, with
  everything there is today: match briefing, `/who`, `/wdr`, nicks and the denickers, party detectors, Fast Buy.
* A page or setting that only works with a profile is shown only while it is active. No feature is lost.
* Until then such settings say what they need: the number denicker and its Bordic key work only on Hypixel (its nicks, its Bed Wars messages, its lifetime
  counters), in every version of Minecraft. (Done.)
* "Run outside Hypixel" goes away: Vigil runs everywhere.
* **Next to Hypixel** (settled on 2026-12-26): **SMP** and **PvP**, two general ones to which everybody can add the addresses of their servers, and
  **PvP Club** (mcpvp.club). Everybody can also make profiles of their own: a name, SMP or PvP, how one fights there, and the addresses. **Since 1.0-dev.64**, under
  Settings → General → Your servers. Status names the profile that is used.
* An SMP has no lobbies and no matches, so its profile looks for neither: the checks run from the moment one joins until one leaves. On a server for PvP they
  begin with the first hit between two players, as with "Run outside Hypixel".

**Settled:** some servers have lobbies full of people and NPCs without any match. What must not be analyzed there has to be recognized without knowing
the server, and a fight does that: nobody can hit anybody in a lobby. In newer versions, with "Run outside Hypixel" on, the checks begin with the first hit between two
players and end with the change of the world or the server. A server's own figures, mobs and falls do not count, and neither does what the sidebar says, unless it names a
match by itself. (Since 1.0-dev.54. In 1.8.9 only on servers that have a profile, since 1.0-dev.64.)

## 3. Better evidence for the checks there are

* **Who hit whom.** Since 1.19.4 the server says so with each hit. Vigil still works it out from positions and swings. Reading it helps Reach, KillAura and
  Velocity, and gives several of the new checks their base. The largest gain here. (A server that is itself a 1.8 does not say it; what Hypixel sends to a newer
  game is to be looked up in a recording.)
* **Compared with the others.** Servers change knockback and speed. If everyone on a server is pushed half as far, nobody there is cheating. Velocity and Speed
  get a second look: is this player different from the rest? **Both do since 1.0-dev.53**, for newer versions: Velocity once three others were hit there, Speed
  and BHop's hop speed once three others have run there. That only ever makes a check more lenient.
* **Recorded positions counted by time, not by number.** Velocity went wrong with that on slow computers (found on 2026-12-24); this is corrected in the
  current roadmap. The others were looked through on the same day: they go by time already.
* **AutoClicker** for modern combat: not clicks a second, but how exactly each hit falls on the end of the pause.
* **NoSlow and FastEat** by the item's own times, which the modern game knows.
* Recordings of honest play for each set of rules, replayed with every change.

## 4. New checks for modern combat

What another player's game can see decides what is possible: positions, turns and swings 20 times a second; what is held and worn; sounds, effects and hits.
Not seen: keys, clicks and menus. A single event never says anything, because the network can put two actions into one tick. What counts is how often and
how evenly it happens.

| Group | Check | What gives it away | Risk of accusing honest players |
|---|---|---|---|
| Blatant | Fly, Jesus, Spider (**one check since 1.0-dev.53**, in beta); ElytraFly, Step, Phase | movement that nothing in the world explains | Low, once wind charges, riptide, boats, levitation and plugins are known |
| | FastEat, FastBow | done before the item's time is over. A modern server counts that time by itself, so this only works on a server that is a 1.8 | Low |
| Totems | AutoTotem (**since 1.0-dev.53**, in beta) | the next totem is in the hand within a tick or two, every time | Low |
| Crystals | Crystal Aura (**since 1.0-dev.53**, in beta) | blows crystals up without looking there, or sooner than their connection can have shown them. Since 1.0-dev.56 also: turns to one crystal after the other and looks at exactly the same height of each; or each one is gone after the same time, and the next follows as evenly | Low |
| | AutoAnchor (**since 1.0-alpha.4**, in beta) | anchor, glowstone and explosion within four ticks, again and again. With the pauses of a hand it cannot be told from one | Low |
| Mace | AutoMace (**since 1.0-dev.53**, in beta) | changes to the mace in the tick of the hit and back, at every fall. Since 1.0-dev.55 also: what was held before the mace or a lunging spear is back in the hand within three ticks, blow after blow | Medium |
| | — Stun Slam (**since 1.0-dev.54**, part of AutoMace, in beta) | axe on the shield and the mace after it in 0 or 1 tick, again and again | Medium: skilled players and macros come close; the spread decides |
| | — attribute swapping | the damage of one weapon with the hit of another | Medium: allowed on some servers |
| | BreachSwap (**since 1.0-alpha.4**, in beta) | the mace comes in for a blow with the sword, on the ground, and is in the hand for equally long at 8 of 12 blows | Medium: a legitimate technique; only equal times in a row count |
| Shields | Shield Drain (**since 1.0-dev.55**, part of AutoMace, in beta) | the axe and the mace follow each other within a tick or two, and the item from before is back at once | Medium |
| | ShieldBreaker (**since 1.0-dev.55**, in beta) | the axe is in the hand for one to three ticks when it takes a shield down, every time | Medium: a hand manages it now and then, not in a row |
| | AutoBlock with a shield (**since 1.0-dev.66**, part of AutoBlock) | hits with an axe, a mace or a spear while the shield is up. With a sword it was seen before. What somebody drops swings the arm too, and is left out | Low: the game does not let anybody do it |
| | AutoShield (**waits for recordings**) | the shield is up right before each hit, and only then. A hit on a shield hurts nobody, so it has to be known some other way | Medium |
| Elytra | Elytra swap (**waits for recordings**: there is none yet in which somebody changes them) | the item is in the hand for the same single tick at every change. The change itself takes one tick for everybody, with a click of the right button | Medium |
| Aim | TriggerBot (**since 1.0-dev.63**, in beta) | the pause between two hits is the same to the tick, every time (Vape v4: 46 of 46; players: at most 5 of 12). How soon it hits after the opponent is under the crosshair cannot be told from a hand | Medium: only blatant settings show it |
| | HitBoxes (**since 1.0-alpha.4**, in beta) | hits with a weapon while the view is 4° or more beside the body, much more often than the one in 14 of real matches. Half a block to one and a half wider stays unnoticed: connections do that too | Medium |
| | AimAssist (**measured on 2026-12-26, left out**) | turns that follow the opponent too smoothly. A good hand follows as closely, and others see a player turn only every second tick | **High** |
| Pearl | AutoPearlCatch (**since 1.0-dev.63**, in beta) | the pearl, or the wind charge that catches it, is in the hand for a single tick, every time (Vape v4's PearlCatch: at 51 of 51; by hand 3 ticks or more) | Medium: a legitimate technique, but no hand is that fast in a row |
| Spear | LungeSwap (**since 1.0-dev.55** in AutoMace, a check of its own since 1.0-dev.63, in beta) | the spear is in the hand for equally long, to the tick, every time | **High**: a legitimate technique. One quick swap says nothing, only many in a row do |

How it is built: 1.8.9 keeps the checks it has. Since 1.0-dev.55 FakeLag, Nuker and SafeWalk stand behind them, and some of the old ones have one indicator more.
From 1.21.11 on the engine has the new ones behind them, each in beta. AutoTotem watches the other
hand: how long it stays empty after a totem saved somebody, less their latency. Since 1.0-dev.55 also whether it is the same time again and again, however
long. The main hand is left out, because changing the slot looks the same there.
AutoMace goes by the server's own word for such a hit, and by how long the mace was seen in the hand around it; it rests where 1.8's combat is used.
Its second indicator is the stun slam: a shield that was up against the attacker goes down while they hold an axe, and their mace hurts within a tick. (The game
tells nobody of that blow, because the victim is protected for half a second then; the shield, the hands and the victim's health show it.)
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
Fly knows what is under a player's whole width, and who may fly by their game mode; hovering, walking on water and climbing are three indicators of one check.

Order: who hit whom (part 3), then the rows with low risk, then the rest. Every check starts in beta. "Evidence only" may never alert by itself.

## 5. New checks for 1.8 combat

| Check | What gives it away | Risk |
|---|---|---|
| Criticals (**since 1.0-dev.53**, for newer versions, in beta) | critical hits without having jumped or fallen; only where nobody else near the victim did | Low |
| Breaking beds through blocks (**Nuker, since 1.0-dev.53**, in 1.8.9 since 1.0-dev.55) | the server shows everybody who breaks which block: nobody looks at it, or whole blocks are on every side of it | Low |
| Blink, FakeLag (**since 1.0-dev.53**, in 1.8.9 since 1.0-dev.55) | the position stands still and then jumps, always in fights and never elsewhere; long silences one right after another, all of them about equally long. Since 1.0-dev.56 also: cut off for seconds in fight after fight and never elsewhere, and a silence after which the hits meanwhile push them no more | Medium: bad connections do the same, so each player is compared with themselves outside of fights |
| KnockbackDelay (**since 1.0-dev.55**, part of FakeLag) | some pushes begin late and others at once, or hits on the ground push later than hits in the air. Since 1.0-dev.56 also: every push comes much later than the ping that the server tells | Medium |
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

Since 1.21.11 also: software that charges and sets off a respawn anchor, and software that hits an end crystal as soon as it is there. Their keys come at the
same times as those of a practised hand: the glowstone is in the hand for 2 to 4 ticks with software and for 2 to 5 by hand.

## 6. No text is cut off

In many places a text that does not fit ends in "…", and nothing shows the rest: no tooltip, no second line. Everywhere, one of these:

1. **It fits.** A shorter wording, a second line, or a column that takes the room its neighbor leaves over. This comes first.
2. **A tooltip shows it in full** wherever a text can be of any length: names, notes, evidence, paths, server addresses. The function that shortens a text adds
   the tooltip itself, so that no page can forget it. With the keyboard it appears when the row has the focus.
3. **Notices on the game's screen** have no mouse: there the text has to fit.

To find them: the page comparison draws every page in several sizes already. It then also lists each text that was shortened, with its page, and fails for one
without a tooltip. That list, at the smallest window and the largest text, is the first step. Seen so far, on Status: "Movement attributes", "Server
positions", and the folder's path under "Location", which runs over the edge of its card when it is long.

## To decide when it begins

1. Attribute swapping and Stun Slams by hand are allowed on some servers. Does a profile say what its server allows?
2. Do Records and history stay one list for all servers, or one for each?
