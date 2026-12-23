#!/usr/bin/env python3
"""The files a real Minecraft client needs, for play.py.

  get.py VERSION --to DIR [--fabric]

From Mojang's servers (and Fabric's), each file checked against the publisher's SHA-1. Sounds and languages are left out. Nothing of it
belongs in the repository, and nothing here signs in: play.py runs worlds of its own. Writes DIR/VERSION/launch-LOADER.json.
"""
import argparse
import concurrent.futures
import hashlib
import json
import urllib.request
from pathlib import Path

MANIFEST = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json"
ASSETS = "https://resources.download.minecraft.net"
FABRIC = "https://meta.fabricmc.net/v2/versions/loader"


def read(url: str) -> bytes:
    request = urllib.request.Request(url, headers={"User-Agent": "generic-client"})
    with urllib.request.urlopen(request, timeout=60) as answer:
        return answer.read()


def sha1(data: bytes) -> str:
    return hashlib.sha1(data).hexdigest()


def fetch(url: str, path: Path, digest: str) -> int:
    """One file, unless it is there already; its size when it was downloaded."""
    if path.is_file() and sha1(path.read_bytes()) == digest:
        return 0
    data = read(url)
    if sha1(data) != digest:
        raise SystemExit(f"{url} is not the file its publisher describes")
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)
    return len(data)


def for_windows(library: dict) -> bool:
    if any(library["name"].endswith(x) for x in (":natives-windows-arm64", ":natives-windows-x86")):
        return False
    allowed = not library.get("rules")
    for rule in library.get("rules", []):
        if rule.get("os", {}).get("name", "windows") == "windows":
            allowed = rule["action"] == "allow"
    return allowed and "artifact" in library.get("downloads", {})


def maven_path(name: str) -> str:
    group, artifact, version = name.split(":")[:3]
    return f"{group.replace('.', '/')}/{artifact}/{version}/{artifact}-{version}.jar"


def fabric(version: str, libs: Path) -> tuple[list, str]:
    """The files of Fabric's newest stable loader and its names for this version, and the class that starts it."""
    newest = next(e for e in json.loads(read(f"{FABRIC}/{version}")) if e["loader"]["stable"])
    print("Fabric Loader", newest["loader"]["version"])
    meta = newest["launcherMeta"]
    files = [(e["url"], e["name"], e["sha1"]) for e in meta["libraries"]["client"] + meta["libraries"]["common"]]
    for part in ("loader", "intermediary"):
        name = newest[part]["maven"]
        url = "https://maven.fabricmc.net/"
        files.append((url, name, read(f"{url}{maven_path(name)}.sha1").decode().split()[0]))
    return [(u + maven_path(n), libs / maven_path(n), d) for u, n, d in files], meta["mainClass"]["client"]


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("version")
    ap.add_argument("--to", type=Path, required=True)
    ap.add_argument("--fabric", action="store_true")
    args = ap.parse_args()
    root = (args.to / args.version).resolve()
    entry = next(v for v in json.loads(read(MANIFEST))["versions"] if v["id"] == args.version)
    description = root / "version.json"
    fetch(entry["url"], description, entry["sha1"])
    game = json.loads(description.read_text(encoding="utf-8"))

    libraries = [e["downloads"]["artifact"] for e in game["libraries"] if for_windows(e)]
    libs = root / "libs"
    jobs = [(a["url"], libs / a["path"], a["sha1"]) for a in libraries]
    client, names = game["downloads"]["client"], game["downloads"].get("client_mappings")
    jobs.append((client["url"], root / "client.jar", client["sha1"]))
    if names:
        jobs.append((names["url"], root / "names.txt", names["sha1"]))
    index = game["assetIndex"]
    listed = root / "assets/indexes" / f"{index['id']}.json"
    fetch(index["url"], listed, index["sha1"])
    for name, a in json.loads(listed.read_text(encoding="utf-8"))["objects"].items():
        if not name.endswith(".ogg") and "/lang/" not in name:
            at = f"{a['hash'][:2]}/{a['hash']}"
            jobs.append((f"{ASSETS}/{at}", root / "assets/objects" / at, a["hash"]))

    loader, start, first = "vanilla", game["mainClass"], []
    if args.fabric:
        loader = "fabric"
        first, start = fabric(args.version, libs)
        # The loader brings its own ASM.
        own = {p.parent.parent for _, p, _ in first}
        jobs = [j for j in jobs if j[1].parent.parent not in own]
    with concurrent.futures.ThreadPoolExecutor(12) as pool:
        size = sum(pool.map(lambda j: fetch(*j), first + jobs))
    print(f"{len(first) + len(jobs)} files, {size / 1e6:.1f} MB downloaded")
    jars = [p for _, p, _ in first + jobs if p.suffix == ".jar"]
    launch = {
        "version": args.version,
        "loader": loader,
        "java": game["javaVersion"]["majorVersion"],
        "main": start,
        "classpath": [str(p) for p in jars],
        "assets": str(root / "assets"),
        "assetIndex": index["id"],
        # How the running game calls its classes: scrambled, by Fabric, or as Mojang does.
        "names": loader if names else "mojang",
        "nameFile": str(root / "names.txt") if names else "",
    }
    out = root / f"launch-{loader}.json"
    out.write_text(json.dumps(launch, indent=1), encoding="utf-8")
    print(out)


if __name__ == "__main__":
    main()
