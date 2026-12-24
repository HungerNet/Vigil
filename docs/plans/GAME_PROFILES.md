# Game profiles: Vanilla and Forge 1.8.9

Step 5 of the [roadmap](../../ROADMAP.md). Branch `next-profiles`. It changes how the runtime speaks to the game, so it is merged into `next` only after
1.0-dev.38 is released.

## Why

Vigil finds everything in the game by name: 36 classes and 153 fields and methods. It knows one set of names, those that Lunar Client's 1.8.9 has
(MCP's). In Mojang's own game `net.minecraft.entity.Entity` is `pk`, and its `posX` is `s`; in Forge the classes are readable and the members are called
`field_70165_t`. Until now Vigil had second names for some members, but none for classes, and none for the types in a method's signature. **So Vigil finds
nothing in Vanilla 1.8.9 and stops at the start**, other than this roadmap first said.

## The cut

One wrapper around the calls into Java translates every name (`vigil-runtime/src/names.rs`). Nothing above it knows about it: the runtime keeps speaking
MCP's names.

| | Lunar Client | Vanilla, OptiFine | Forge |
|---|---|---|---|
| Recognized by | the class `net.minecraft.client.Minecraft` with `getMinecraft` | the class `ave`, loaded by the game's own loader, that holds the running game | the class, with `func_71410_x` |
| Classes and types | passed on | translated | passed on |
| Fields and methods | passed on | translated | translated |
| Vigil's own three Java classes that extend the game's | as compiled | their names rewritten before they are loaded | the same |

* **Where the names are readable, nothing changes.** Java sees the same calls in the same order, so every recorded game replays as before.
* **The table** (`names/1.8.9.txt`) is made by [`tools/names/make_names.py`](../../tools/names/make_names.py) from the published MCP lists, and each row is
  looked up in Mojang's own file. A test fails when the runtime uses a name that the table does not have.
* **A short name is not unique.** `Entity.entityId` is `c`, and `EntityCreeper` has another `c` of the same type. So the class that *declares* the member is
  asked, not the class of the object. Eleven classes would otherwise give a wrong number without any error.
* **What the table does not have does not exist.** An unknown name is never tried as it is: in a scrambled game `a` always finds something.
* Lookups are remembered. Vigil looks up about 13 members in every frame.

## Checks

| | Check | Passes when |
|---|---|---|
| N1 | The table against the real 1.8.9 file (`make_names.py --check`) | every row exists there with that type. **Done** |
| N2 | What Vigil found in two recorded games in Lunar Client, looked up in the real 1.8.9 file | everything is there. **Done** |
| N3 | The probe game with Vanilla's and with Forge's names (`runtime_parity.py probe --variant vanilla`, `forge`): all six scripts | the game gets exactly what it gets under the readable names, no new warning of Java's checker, the recording replays. **Done**: 12 of 12 |
| N4 | The highlight drawn under both sets of names (`runtime_parity.py gl`) | every frame equal to Lunar Client's, in pixels and OpenGL state. **Done**: 240 of 240. With a translator that asks the object's class instead of the declaring one, all 240 differ under Vanilla's names |
| N5 | The frozen recordings of Lunar Client | replay without a difference. **Done**: 38 of 38 |
| N6 | `runtime_perf` | no slower than before. **Done**: readable names cost nothing, the translation 0.02 ms a frame (0.83 instead of 0.81) |
| N7 | A real game, played by a person (LIVE_VALIDATION.md): Vanilla 1.8.9 and Forge 1.8.9, one match each | names, checks, highlight, menu, chat; then they are "tested" |
| N8 | The real Minecraft 1.8.9 and Forge 11.15.1.2318, played by a script on GitHub's computers, with this branch's Vigil.exe and a server of its own (`tests/real-game/play_1_8_9.py`, on the branch `next-1.21.11`) | Vigil.exe finds the game and loads Vigil, every name is found, the menu opens and closes, honest players are not reported, cheats are, and the game ends. **Done** on 2026-12-23, in both: Speed 94 and 93 %, NoSlow 92 and 55 %; the game ends 0.7 s after its window is closed |

In these two variants, the probe game's classes have the real game's interfaces, and every class has a wrong field under each short name that it inherits.
The events of N3 do not need the declaring class (Vigil mostly asks that one anyway); the size of the highlight's box in N4 does.

## Order

1. The table and the translator. **Done.**
2. The launcher takes a window "Minecraft 1.8.9", and says "Minecraft 1.8.9" instead of "Lunar Client" where it means any client. **Done.**
3. Status says which game it is in, and how far Vigil was tried there: as [`compatibility.json`](../COMPATIBILITY.md) says it. So do the first start and the report. **Done.**
4. N7. **Done** (1.0-dev.41).
5. The profile as data: what a version supports, check by check. It starts with the second version (1.21.11), because 1.8.9 has one answer for all clients.

## Fabric 1.8.9 (1.0-dev.47)

[Legacy Fabric](https://legacyfabric.net/) brings Fabric's own loader to 1.8.9, on Java 8, with names of its own for the classes too (`net/minecraft/class_1600` is
`Minecraft`). They are the last word of each line of `names/1.8.9.txt`; `Naming::Fabric189`. Everything else is as in Vanilla, so the checks are the same. The mod says
that it is for 1.8.9 too, and Vigil.exe finds the game by its window as it finds Vanilla's. Proof: the names' tests, and `play_1_8_9.py --fabric` on GitHub's computers,
with Vigil.exe and with the mod.

## Not in this step

* **OptiFine** keeps Vanilla's names and replaces some classes. Vigil should work with it; nobody has tried.
* **Other clients** (Badlion, Feather, LabyMod): the names may fit, but some of them protect themselves against other programs. Vigil does not take their windows by itself.
* **Mods that replace the class that draws the world.** Vigil then keeps the highlight off, as today.
