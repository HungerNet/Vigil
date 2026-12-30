# Privacy policy

Vigil has no accounts, no analytics, no telemetry, and no automatic reports. The people who make it receive nothing from your computer. What it sees in the game
stays in one folder on your computer, and it asks the internet for four things only, listed here in full.

## What leaves your computer

| What | When | What is sent | To whom | How to switch it off |
|---|---|---|---|---|
| Skin denicker | A nicked player is in your game. Off until you turn it on | The account number that the player's skin names, normally once per player | Mojang (`sessionserver.mojang.com`), the service the game itself uses for skins | The first start and Utilities → Skin denicker |
| Number denicker | A nicked player's final kill or bed is announced with its number. Off until you turn it on and enter your own Bordic key | That number, and your key | Bordic (`bordic.xyz`) | Utilities → Number denicker |
| What Vigil works with | Once a day while the game runs, from the end of the introduction on. On until you turn it off | Nothing about you: it fetches [one file](../compatibility.json) of this project, which says how far Vigil was tried in each version of the game | GitHub (`raw.githubusercontent.com`) | The last page of the introduction, or Settings → Updates → Look up what Vigil works with. Vigil then shows the list it came with |
| Look for a new version | Every few hours while it waits in the background, or when you choose it. Only a Vigil that you installed, and only if you agreed when installing | Nothing about you: it fetches a small file from this project's releases. If you then choose **Update** on Windows, it also fetches the new version from there; elsewhere a click opens the download page in your browser | GitHub (`github.com`) | The menu of Vigil's icon |
| Look for a new version, Vigil Mod | Every few hours while the game runs, from the end of the introduction on. On until you turn it off | Nothing about you: it fetches a small file from this project's releases. If you then choose **Update to …**, or have switched on **Update by itself**, it also fetches the new version from there. **Get version …** opens the download page in your browser | GitHub (`github.com`) | The last page of the introduction, or Settings → Updates → Tell me about new versions |

Every request goes over HTTPS, names itself "Vigil", carries no cookies and says nothing about you. As with every request on the internet, the other side sees your
internet address; what it does with it is written in its own policy
([Mojang, which is Microsoft](https://privacy.microsoft.com/privacystatement),
[GitHub](https://docs.github.com/site-policy/privacy-policies/github-general-privacy-statement)).

**Discord** is the one program on your computer that Vigil tells something, and only if you switch on **Show Vigil on Discord** (the introduction, or
Settings → Discord). Vigil itself sends nothing over the internet for it: it tells the Discord app beside it, which shows it on your profile to whoever can see your
activity there, under [Discord's own policy](https://discord.com/privacy).

| Switch | What Discord is told |
|---|---|
| Show Vigil on Discord. Off until you turn it on | That you play with Vigil, the version of Minecraft, and since when; and a button **Get Vigil** for others, which opens Vigil's downloads on GitHub |
| Server and game. On, but without the first it does nothing | "Hypixel" and which of its games, or the name of another server that Vigil knows by itself; whether you are in a lobby, a match, a world of your own or the menus. Any other server is only "a server": never its address, nor the name you gave it |
| Numbers of the match. Off until you turn it on | How many players Vigil watches in your match, and how many of them it has flagged |

It never has a player's name, yours included. Switched off, or with the game closed, it is gone from your profile.

Vigil finds Minecraft by the title of its window. Where a mod has changed the title, `Vigil.exe` asks Windows how that Java program was started, to
learn the version of the game. That line also holds the sign-in that the game's launcher passes on: Vigil keeps nothing but the version,
erases the rest at once, and never writes it down or sends it. Vigil Inject on Linux and macOS finds the game by how its Java program was started, with the same care.

In the game, Auto GLHF, Auto GG, Auto /who and, in 1.8.9, Fast Buy send the server the same message, command, or click that you would. All are off until you turn them on.

Vigil does not read your password, your login, or your launcher's account files.

## What stays on your computer

Everything is in `%LOCALAPPDATA%\Vigil` (on Linux: `~/.local/share/Vigil`; on macOS: `~/Library/Application Support/Vigil`), as files you can open. Nobody but you gets them, unless you send them to someone.

| Folder or file | What is in it |
|---|---|
| `config.json` | Your settings, and your Bordic key if you entered one |
| `history` | Players with something against them: names, sessions, detections, the highest suspicion; and whom you marked, with your notes. The first part is on from the start: Settings → Data → Player history |
| `history/matches.json`, `matches` | Your past matches: when, how long, on which server, and in which mode, and what Vigil had on the players it flagged. At most 500 matches, and the players of the latest ones (100 at most). On from the start: Settings → Data → Match history |
| `cards` | Evidence cards that you saved: pictures with a player's name and Vigil's evidence |
| `profiles`, `exports`, `imports` | Player records that you saved, exported, or were given. With "Evidence replays" on (Settings → Replays), a record also holds the seconds around each piece of evidence: where the players near it stood and looked, with their names |
| `sessions` | Every detection and its evidence, with player names. On from the start: Settings → Data → Session journal |
| `compatibility.json` | The newest list of what Vigil works with. Nothing about you |
| `logs` | What Vigil did, with the names in its alerts. A file starts again at 4 MB; the one before is kept |
| `replays` | Whole matches to watch again in Minecraft, only if you switched on Settings → Replays → Save matches as replays (up to 512 MB unless you set another limit, then the oldest go). They hold the blocks around you, the players' names, skins, positions, and items, Vigil's evidence, the server's address, items on the ground, mobs, and what signs say. The chat, with your private messages, only if you switch on "Keep the chat in replays". On SMPs only if you switch on "Save SMPs, too". To show one, Vigil runs a small server that only this computer can reach |
| `check recordings`, `developer recordings` | What the checks saw (Help → Record now), and every call between Vigil and the game, for finding faults and for setting the checks right, only when you start them, or of each match if you switched on Record every match there (Minecraft 1.21.11 and later; up to 1 GB unless you set another limit, then the oldest go). **They hold player names, chat, and the server's address**, never your Bordic key or how you sign in. "Make a copy to send" writes a copy without them to `check recordings/to send`, with a list of who is who beside it that is for you alone. Only if you switch on "Player names in the copy" before, which is off again after each start of the game, the players' names stay in it (never the chat, the server's address, or the numbers of their accounts). Vigil sends none of these files |
| `mod` | The Vigil library that the mod loads into the game, and a newer version of the mod that it has fetched. Nothing about you |
| `Vigil-Inject.jar` | Vigil Inject's file on Linux; on macOS it is in `~/Library/Vigil`. Nothing about you |
| `diagnostics` | Reports that you saved, which hold no player names, and the files that Help made for an email: they hold what you chose there. Logs and detections have players' names in them; recordings have none unless you want that, and never the chat. Replays, developer recordings, and records go in as they are, with names, notes, and chat, only if you choose them; settings go in without your Bordic key. Beside a file with recordings is a list of who is who, for you alone. Vigil opens the email in your own mail program; nothing is sent before you send it |

Replays, check recordings, evidence cards, and exported profiles can go to other folders: Settings → Storage. There they are in a folder `Vigil`.

Look into a file before you attach it to a public bug report. The diagnostics report is made for that.

## How to delete it

Close the game and delete the folder, and the `Vigil` folders in the places you chose under Settings → Storage: nothing else deletes those. Or, if you installed Vigil: remove it with the menu of its icon, in Windows' list of apps, or on Linux with a right click in the applications menu, and tick
"Delete settings, records, and history too". The Vigil mod is removed by deleting its file from the folder `mods`. On Linux and macOS, if you wrote Vigil's line
`-javaagent:…` into your launcher, take that out first: without the file the game does not start. Files that you put into `imports` yourself stay.

## Changes

Vigil gets no new reason to use the internet without being named here first, in the same release. This page's history is public, like all of
[Vigil's source code](https://github.com/HungerNet/Vigil/commits/master/docs/PRIVACY.md).
