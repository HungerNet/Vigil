# How Vigil came here

The plans and reports of finished work are not kept beside the code: they said what was true then. All of them are in Git under the tag
[`plans-and-reports`](https://github.com/HungerNet/Vigil/tree/plans-and-reports/docs/history), in `docs/history` and `docs/plans`. What still holds of them is in [ARCHITECTURE.md](ARCHITECTURE.md) and
[DESIGN.md](DESIGN.md). What each version brought is on its [release page](https://github.com/HungerNet/Vigil/releases).

| Versions | What |
|---|---|
| 2.0, then counted anew from 1.0-dev.7 | A new beginning under the name Vigil: new detection, an interface of its own, one file to download |
| 1.0-dev.10 to .36 | From C++ to Rust, one part after the other, each compared with the C++ one before it took over: formats, engine (.18), services (.23), interface (.25), launcher (.31), game runtime (.34), platform (.36) |
| 1.0-dev.37 to .41 | Drawing without old OpenGL; the first start and a simpler interface; installing and updating; Vanilla and Forge 1.8.9 |
| 1.0-dev.42, .43 | Minecraft 1.21.11, then 26.1.2 to 26.4.1 with Vulkan |
| 1.0-dev.44 to .52 | Vigil Mod; Linux and macOS; asking before it connects |
| 1.0-dev.53 to .69 | Rules of combat, checks for modern combat, server profiles, recordings to send; Vigil Inject for Linux and macOS (.58); updates by itself (.61, the mod .65); the code tidied (.66) |
| 1.0-alpha.1 and later | 2026-12-26 |

The last commit with the C++ runtime is `227451b`, with the C++ platform `2d150be`. The repository's recordings from the time of C++ say in their README which build made them.
