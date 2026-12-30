# compatibility.json

[`compatibility.json`](../compatibility.json) says what Vigil works with: each version of Minecraft, client, mod loader, and system, for Vigil Inject and
Vigil Mod. vigilclient.com reads it, and so does Vigil from 1.0-dev.46 on. A change on `master` reaches both without a new release.

It says what is known. It switches nothing on or off: which games Vigil enters is in its code.

## After a test

Find the line by its four names, for example `"minecraft": "26.4.1", "client": "lunar", "loader": "fabric", "edition": "inject"`, and change what `testing`
says about the system:

```json
"testing": { "windows": {"level": "verified", "vigil": "1.0-dev.45", "date": "2026-12-24"} }
```

| `level` | Shown as | When |
|---|---|---|
| `verified` | Verified | A person played a full match with it |
| `checked` | Checked | It ran in the real game and everything tried worked, but no full match |
| `automated` | Auto-tested | GitHub's computers play the real game with it |
| `untested` | Untested | It should work, but nobody has tried |
| `broken` | Known problem | It does not work properly; `note` says what is wrong |

Change `updated` at the top as well. `python tools/ci/compatibility.py` says whether everything is right; GitHub runs it with every change of the file.
**Edit it only on `master`**: the other branches get it from there.

A fault in several combinations goes into `issues`: with `since` and `fixedIn` if only some versions of Vigil have it, and with `editions`, `systems`,
`minecraft`, `clients`, and `loaders` for where it is. What is left out means all of them.

## For the website

Address: `https://raw.githubusercontent.com/HungerNet/Vigil/master/compatibility.json`. GitHub keeps a copy for some minutes, so a change is not there at once.

* `combinations` has exactly one entry for each supported version, supported client, loader, and edition. So a table never has a gap.
* **A cell**, for one entry and one system: if `testing` has the system, its `level`. Otherwise the entry's `support`, and if that is `supported`, the
  one that `editions` has for the system.
* **For one version of Vigil**: before `since`, and from `until` on, the combination is not supported. An issue counts from its `since` until before its `fixedIn`.
* Names and explanations for both are in `support` and `testing`; `rank` sorts the levels. Show a level that you do not know as "Untested".
* Clients that are not supported yet are only in `clients`, with their `support`.
* `schema` changes when an old reader would read the file wrongly. New names can come without that: ignore what you do not know.
