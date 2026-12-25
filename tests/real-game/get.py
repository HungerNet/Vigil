#!/usr/bin/env python3
"""The files a real Minecraft client needs, for play.py.

  get.py VERSION --to DIR [--runtime] [--fabric | (--neoforge | --forge) --java JAVA.EXE] [--beside sodium iris …]

From Mojang's servers (and Fabric's, NeoForge's or Forge's), each file checked against the publisher's SHA-1. Sounds and languages are left out.
--runtime: also the Java that Mojang's launcher runs this version with. Nothing of it belongs in the repository, and nothing here signs in:
play.py runs worlds of its own. Writes DIR/VERSION/launch-LOADER.json.
"""
import argparse
import concurrent.futures
import hashlib
import json
import platform
import subprocess
import sys
import urllib.parse
import urllib.request
from pathlib import Path

MANIFEST = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json"
ASSETS = "https://resources.download.minecraft.net"
FABRIC = "https://meta.fabricmc.net/v2/versions/loader"
NEOFORGE = "https://maven.neoforged.net/{}/net/neoforged/neoforge"
FORGE = "https://maven.minecraftforge.net/net/minecraftforge/forge"
FORGE_NAMES = "https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json"
# This system, as Mojang names it: for libraries, for its Java, and the program in that.
SYSTEM, JAVAS, JAVA = {
    "win32": ("windows", "windows-x64", "bin/java.exe"),
    "linux": ("linux", "linux", "bin/java"),
    "darwin": ("osx", "mac-os-arm64" if platform.machine() == "arm64" else "mac-os", "jre.bundle/Contents/Home/bin/java"),
}[sys.platform]
# Libraries of the same system for other processors.
OTHERS = {"windows": ("windows-arm64", "windows-x86"), "linux": ("aarch_64", "linux-arm64"),
          "osx": ("macos", "x86_64") if platform.machine() == "arm64" else ("arm64", "aarch_64")}[SYSTEM]
RUNTIMES = "https://launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json"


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


def for_this_system(library: dict) -> bool:
    if len(library["name"].split(":")) > 3 and library["name"].endswith(OTHERS):
        return False
    allowed = not library.get("rules")
    for rule in library.get("rules", []):
        if rule.get("os", {}).get("name", SYSTEM) == SYSTEM:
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


def neoforge(version: str, root: Path, java: str) -> tuple[list[Path], dict]:
    """NeoForge's newest build for this version, put together by its own installer in a folder of its own: its libraries and its start."""
    builds = json.loads(read(NEOFORGE.format("api/maven/versions/releases")))["versions"]
    # 1.21.11 is 21.11.x, 26.4.1 is 26.4.1.x, and 26.4 is 26.4.0.x: "26.4." alone would find 26.4.1's too.
    start = version.removeprefix("1.") + ("." if version.count(".") == 2 else ".0.")
    mine = [b for b in builds if b.startswith(start)]
    build = next((b for b in reversed(mine) if "-" not in b), mine[-1] if mine else None)
    if build is None:
        raise SystemExit(f"NeoForge has no build for {version}")
    print("NeoForge", build)
    return installed(root / "neoforge", NEOFORGE.format("releases") + f"/{build}/neoforge-{build}-installer.jar", f"neoforge-{build}",
                     "--install-client", java)


def forge(version: str, root: Path, java: str) -> tuple[list[Path], dict]:
    """The same with Forge's build for this version: the one it recommends, or else its newest."""
    named = json.loads(read(FORGE_NAMES))["promos"]
    build = named.get(f"{version}-recommended") or named.get(f"{version}-latest")
    if build is None:
        raise SystemExit(f"Forge has no build for {version}")
    print("Forge", build)
    both = f"{version}-{build}"
    return installed(root / "forge", f"{FORGE}/{both}/forge-{both}-installer.jar", f"{version}-forge-{build}", "--installClient", java)


def installed(home: Path, url: str, name: str, order: str, java: str) -> tuple[list[Path], dict]:
    described = home / f"versions/{name}/{name}.json"
    if not described.is_file():
        installer = home / "installer.jar"
        fetch(url, installer, read(url + ".sha1").decode().split()[0])
        (home / "launcher_profiles.json").write_text('{"profiles": {}}', encoding="utf-8")  # it asks for a launcher's
        subprocess.run([java, "-Xmx2g", "-jar", installer, order, home], cwd=home, check=True, stdout=subprocess.DEVNULL)
    about = json.loads(described.read_text(encoding="utf-8"))
    libraries = home / "libraries"
    jvm = [a.replace("${library_directory}", str(libraries)) for a in about["arguments"]["jvm"]]
    jars = [libraries / e["downloads"]["artifact"]["path"] for e in about["libraries"]]
    return jars, {"main": about["mainClass"], "jvm": jvm, "arguments": about["arguments"]["game"]}


def others(names: list[str], loader: str, version: str, to: Path) -> list[Path]:
    """The newest release of other people's mods for this version, and what they need, from Modrinth."""
    api, found, left = "https://api.modrinth.com/v2/", {}, [(n, None) for n in names]
    while left:
        name, exact = left.pop(0)
        project = json.loads(read(f"{api}project/{name}"))["id"]
        if project in found:
            continue
        if exact:
            choice = json.loads(read(f"{api}version/{exact}"))
        else:
            asked = urllib.parse.urlencode({"loaders": json.dumps([loader]), "game_versions": json.dumps([version])})
            fitting = json.loads(read(f"{api}project/{project}/version?{asked}"))
            choice = next((v for v in fitting if v["version_type"] == "release"), fitting[0] if fitting else None)
        if choice is None:
            raise SystemExit(f"{name} has no file for {loader} {version}")
        file = next((f for f in choice["files"] if f["primary"]), choice["files"][0])
        found[project] = to / Path(file["filename"]).name
        fetch(file["url"], found[project], file["hashes"]["sha1"])
        print("beside Vigil:", name, choice["version_number"])
        left += [(d["project_id"], d.get("version_id")) for d in choice["dependencies"] if d["dependency_type"] == "required" and d.get("project_id")]
    return list(found.values())


def runtime(component: str, to: Path) -> tuple[list, Path]:
    """The files of Mojang's Java for this system, and its program."""
    there = json.loads(read(RUNTIMES))
    # (There is no Java 8 for Apple silicon: such a Mac runs the one for Intel, as with Mojang's launcher.)
    about = (there[JAVAS][component] or there["mac-os"][component])[0]
    listed = read(about["manifest"]["url"])
    if sha1(listed) != about["manifest"]["sha1"]:
        raise SystemExit("the list of Java's files is not the one its publisher describes")
    print("Java", about["version"]["name"])
    home = to / component
    raw = {name: f["downloads"]["raw"] for name, f in json.loads(listed)["files"].items() if f["type"] == "file"}
    for name in raw:
        if not (home / name).resolve().is_relative_to(home):
            raise SystemExit(f"{name} would be written outside of {home}")
    return [(f["url"], home / name, f["sha1"]) for name, f in raw.items()], home / JAVA


def may_run(java: Path) -> None:
    """The programs of the Java that `runtime` brought."""
    for program in java.parent.parent.glob("**/*"):
        if program.parent.name == "bin" or program.name in ("jexec", "jspawnhelper"):
            program.chmod(0o755)


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("version")
    ap.add_argument("--to", type=Path, required=True)
    ap.add_argument("--runtime", action="store_true")
    ap.add_argument("--fabric", action="store_true")
    ap.add_argument("--neoforge", action="store_true")
    ap.add_argument("--forge", action="store_true")
    ap.add_argument("--java", default="java", help="runs NeoForge's and Forge's installer")
    ap.add_argument("--beside", nargs="+", default=[], help="other people's mods, by their names at Modrinth, for the game that Vigil is in")
    args = ap.parse_args()
    root = (args.to / args.version).resolve()
    entry = next(v for v in json.loads(read(MANIFEST))["versions"] if v["id"] == args.version)
    description = root / "version.json"
    fetch(entry["url"], description, entry["sha1"])
    game = json.loads(description.read_text(encoding="utf-8"))

    libraries = [e["downloads"]["artifact"] for e in game["libraries"] if for_this_system(e)]
    libs = root / "libs"
    jobs = [(a["url"], libs / a["path"], a["sha1"]) for a in libraries]
    client, names = game["downloads"]["client"], game["downloads"].get("client_mappings")
    jobs.append((client["url"], root / "client.jar", client["sha1"]))
    if names:
        jobs.append((names["url"], root / "names.txt", names["sha1"]))
    index = game["assetIndex"]
    assets = args.to.resolve() / "assets"
    listed = assets / "indexes" / f"{index['id']}.json"
    fetch(index["url"], listed, index["sha1"])
    for name, a in json.loads(listed.read_text(encoding="utf-8"))["objects"].items():
        if not name.endswith(".ogg") and "/lang/" not in name:
            at = f"{a['hash'][:2]}/{a['hash']}"
            jobs.append((f"{ASSETS}/{at}", assets / "objects" / at, a["hash"]))

    loader, start, first = "vanilla", game["mainClass"], []
    if args.fabric:
        loader = "fabric"
        first, start = fabric(args.version, libs)
        # The loader brings its own ASM.
        own = {p.parent.parent for _, p, _ in first}
        jobs = [j for j in jobs if j[1].parent.parent not in own]
    java, brings = "", []
    if args.runtime:
        brings, java = runtime(game["javaVersion"]["component"], args.to.resolve() / "java")
    with concurrent.futures.ThreadPoolExecutor(12) as pool:
        size = sum(pool.map(lambda j: fetch(*j), first + jobs + brings))
    if java:
        may_run(java)
    print(f"{len(first) + len(jobs) + len(brings)} files, {size / 1e6:.1f} MB downloaded")
    jars, own_start = [p for _, p, _ in first + jobs if p.suffix == ".jar"], {}
    installs = args.neoforge or args.forge
    if installs:
        loader = "neoforge" if args.neoforge else "forge"
        brought, own_start = (neoforge if args.neoforge else forge)(args.version, root, str(java) or args.java)
        # A library that both have: the loader's.
        own = {p.parent.parent.relative_to(root / loader / "libraries") for p in brought}
        jars = brought + [p for p in jars if not p.is_relative_to(libs) or p.parent.parent.relative_to(libs) not in own]
    launch = {
        "version": args.version,
        "loader": loader,
        "java": game["javaVersion"]["majorVersion"],
        "runtime": str(java),
        "main": start,
        "classpath": [str(p) for p in jars],
        "assets": str(assets),
        "assetIndex": index["id"],
        # How the running game calls its classes: scrambled, by Fabric, or as Mojang does.
        "names": loader if names and not installs else "mojang",
        "nameFile": str(root / "names.txt") if names and not installs else "",
        "mods": [str(p) for p in others(args.beside, loader, args.version, root / f"mods-{loader}")],
        **own_start,
    }
    out = root / f"launch-{loader}.json"
    out.write_text(json.dumps(launch, indent=1), encoding="utf-8")
    print(out)


if __name__ == "__main__":
    main()
