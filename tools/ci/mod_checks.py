#!/usr/bin/env python3
"""The Vigil mod's file (tools/make_mod.py, docs/plans/MOD.md), and what it does in a Java program.

  python mod_checks.py file  --dll Vigil.dll --work DIR [--so libvigil_dll.so] [--dylib libvigil.dylib]
  python mod_checks.py loads --dll Vigil.dll --work DIR [--java java.exe]        on Linux with --so instead of --dll, on macOS with --dylib

file    made twice it is the same; what is in it, and nothing else; each loader's description names Vigil, this version, the
        right versions of Minecraft and a class that is there; Java 8's bytecode; the library is the one of this build.
loads   a Java program starts the mod as a loader does, with a private data folder:
          first    the library is put where it belongs, whole, and loaded
          again    a damaged file is repaired, an older version's is removed, what is not Vigil's stays
          two      two games at once, then a third with another version: every one loads its own
          broken   a library that cannot be loaded is one line in the log, and the program goes on
          fetched  a newer version that Vigil has fetched: used only when the owner has signed it and it is newer, twice without a sign of life,
                   and whatever is wrong with it, the mod's own library is loaded
          alone    Vigil itself without a Minecraft: it waits for the game's thread; when there is one, but no game, it gives
                   up after 45 s and says so in its log and in its claim. It opens no
                   window, and the program goes on
        Needs a JDK (11 or newer); without one it ends with 77. Takes about 50 s.
"""
from __future__ import annotations

import argparse
import ctypes
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import threading
import time
import tomllib
import zipfile
from collections.abc import Callable
from ctypes import wintypes as w  # (there on Linux too)
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
import make_mod  # noqa: E402
import sign_update  # noqa: E402

WINDOWS, MAC = sys.platform == "win32", sys.platform == "darwin"
FILE = "Vigil-mod.dll" if WINDOWS else "libVigil-mod.dylib" if MAC else "libVigil-mod.so"
FILES = {"META-INF/MANIFEST.MF", "META-INF/neoforge.mods.toml", "META-INF/mods.toml", "fabric.mod.json", "mcmod.info", "pack.mcmeta", "LICENSE", "ADDITIONAL_PERMISSION.md", "vigil/icon.png", "vigil/version",
         *(f"vigil/mod/{c}.class" for c in ("Agent", "Config", "Fabric", "Forge", "Library", "ModMenu", "NeoForge", "NewForge", "Newer", "Swap"))}
wrong: list[str] = []


def check(ok: bool, what: str) -> None:
    print(("  ok    " if ok else "  WRONG ") + what, flush=True)
    if not ok:
        wrong.append(what)
        if "GITHUB_ACTIONS" in os.environ:
            print(f"::error::{what}", flush=True)


def make(library: bytes, out: Path) -> Path:
    """The mod with `library` as the one for this system."""
    return make_with({make_mod.WINDOWS if WINDOWS else make_mod.MAC if MAC else make_mod.LINUX: library}, out)


def fetched(java: str, library: bytes, newer: bytes, work: Path) -> None:
    """The newer version in Vigil's folder. The key is the test's: a copy of the mod's class has it in the real one's place."""
    ours, others = work / "ours.pem", work / "others.pem"
    for key in (ours, others):
        sign_update.new_key(key)
    real, test, own = sign_update.mods_key().encode(), sign_update.public_key(ours).encode(), make_mod.vigils_version()
    name = make_mod.WINDOWS if WINDOWS else make_mod.MAC if MAC else make_mod.LINUX

    def mod(content: bytes, version: str, out: Path) -> Path:
        files = make_mod.entries({name: content}, version, make_mod.minecrafts())
        files["vigil/mod/Newer.class"] = files["vigil/mod/Newer.class"].replace(real, test)
        make_mod.write(files, out)
        return out

    jar = mod(library, own, work / "fetched.jar")
    check(test in zipfile.ZipFile(jar).read("vigil/mod/Newer.class"), "fetched: the test has its own key")
    good = mod(newer, "99.0", work / "99.jar").read_bytes()
    wrong_one = mod(b"MZ, and nothing more", "99.0", work / "99-broken.jar").read_bytes()

    def case(what: str, file: bytes, version: str = "99.0", *, key: Path = ours, classes: int = 1, damage: bool = False, starts: int = 1,
             uses_it: bool = False, tries: str | None = None, lines: int = 1, earlier: bytes | None = None,
             uses_earlier: bool = False, earlier_tries: str | None = None) -> tuple[Path, Program]:
        data = work / "fetched" / what.replace(" ", "-")
        folder = data / "mod" / "next"
        for name, one, its in (("next", file, version), ("good", earlier, "98.0")):
            if one is not None:
                (folder.parent / name).mkdir(parents=True)
                line = sign_update.offer_line(one, its, ['"version": "1.0"'], classes)
                (folder.parent / name / "Vigil-Mod.update").write_bytes(sign_update.signed(line, key))
                (folder.parent / name / "Vigil-Mod.jar").write_bytes(one[:-1] + b"!" if damage else one)
        for _ in range(starts - 1):
            Program(java, jar, data).end()
        p = Program(java, jar, data)
        wanted = place(data, newer if uses_it or uses_earlier else library)
        which = "it" if uses_it else "the earlier one" if uses_earlier else "the own library"
        check(p.started and is_loaded(p, wanted), f"fetched: {what}: {which} is loaded ({p.said()})")
        if earlier is not None:
            count = folder.parent / "good" / "tries"
            now = count.read_text(encoding="utf-8") if count.is_file() else None
            check(now == earlier_tries, f"fetched: {what}: the earlier one: {now}")
        check(len(p.said()) == lines, f"fetched: {what}: {lines} lines in the log")
        now = (folder / "tries").read_text(encoding="utf-8") if (folder / "tries").is_file() else None
        check(now == tries, f"fetched: {what}: {now}")
        check(p.end(), f"fetched: {what}: the program ends as it should")
        return folder, p

    folder, _ = case("a newer version", good, uses_it=True, tries="99.0 1")
    check((folder.parent / "loader").read_text(encoding="utf-8") == f"{sign_update.mods_classes()} {own}", "fetched: Vigil can read what loads it")
    (folder / "tries").unlink()  # (Vigil has drawn.)
    p = Program(java, jar, folder.parents[1])
    check(is_loaded(p, place(folder.parents[1], newer)) and p.end(), "fetched: it is used from then on")
    case("the second try", good, starts=2, uses_it=True, tries="99.0 2")
    case("it never ended well", good, starts=3, tries="99.0 2", lines=0)
    earlier = mod(newer, "98.0", work / "98.jar").read_bytes()
    case("both do well", good, uses_it=True, tries="99.0 1", earlier=earlier)
    case("back to the earlier one", good, starts=3, tries="99.0 2", earlier=earlier, uses_earlier=True, earlier_tries="98.0 1")
    case("neither does well", good, starts=5, tries="99.0 2", lines=0, earlier=earlier, earlier_tries="98.0 2")
    case("back at once", wrong_one, tries="99.0 1", lines=3, earlier=earlier, uses_earlier=True, earlier_tries="98.0 1")
    for what, options in (("signed by another", {"key": others, "tries": "? 9"}), ("another file", {"damage": True, "tries": "99.0 9"})):
        folder, _ = case(what, good, **options)
        check(not (folder / "Vigil-Mod.jar").exists(), f"fetched: {what}: its file is gone")
    folder, _ = case("an older version", good, "0.9", lines=0)
    check(len(list(folder.iterdir())) == 2, "fetched: an older version: it stays for a game with an older file of the mod")
    case("the same version", good, own, lines=0)
    if "-" in own:  # (Its number is lower than this version's.)
        numbers, before = own.split("-")
        after = {"dev": f"{numbers}-alpha.1", "alpha": f"{numbers}-beta.1", "beta": f"{numbers}-rc.1", "rc": numbers}[before.split(".")[0]]
        case("an alpha comes after every dev, and so on", good, after, uses_it=True, tries=f"{after} 1")
    case("it needs other classes", good, classes=sign_update.mods_classes() + 1, lines=0)
    case("Vigil's own offer", good, classes=0, tries="99.0 9")
    case("it cannot be loaded", wrong_one, tries="99.0 1", lines=2)


def swapped(java: str, library: bytes, work: Path) -> None:
    """The program that puts a fetched file in the place of the mod's own."""
    name = make_mod.WINDOWS if WINDOWS else make_mod.MAC if MAC else make_mod.LINUX

    def mod(version: str) -> bytes:
        out = work / "swapped" / "files" / f"{version}.jar"
        make_mod.write(make_mod.entries({name: library}, version, make_mod.minecrafts()), out)
        return out.read_bytes()

    old, new = mod("1.0-dev.1"), mod("99.0")
    source = work / "swapped" / "files" / "99.0.jar"

    def case(what: str, called: str, then: str | None, content: bytes = old, *, sum_: str = "", used: bool = False) -> None:
        folder = work / "swapped" / what.replace(" ", "-")
        folder.mkdir(parents=True)
        (folder / called).write_bytes(content)
        (folder / "other.jar").write_bytes(b"another mod")
        said = folder.parent / f"{folder.name}.txt"
        holds = (folder / called).open("rb") if used else None  # (Python's hold on Windows is as Java's: nobody may delete or replace the file.)
        p = subprocess.Popen([java, "-Xmx128m", "-cp", str(source), "vigil.mod.Swap", str(folder / called), str(source),
                              sum_ or hashlib.sha256(new).hexdigest(), "99.0", str(said)])
        if holds:
            time.sleep(3)
            if WINDOWS:
                check(p.poll() is None and (folder / called).read_bytes() == content, f"swapped: {what}: it waits, and the old file is whole")
            holds.close()
        check(p.wait(60) == 0, f"swapped: {what}: {said.read_text(encoding='utf-8')}")
        there = {f.name: f.read_bytes() for f in folder.iterdir()}
        check(there == {(then or called): new if then else content, "other.jar": b"another mod"}, f"swapped: {what}: {sorted(there)}")

    case("its own name", "Vigil-Mod-1.0-dev.1.jar", "Vigil-Mod-99.0.jar")
    case("another name", "vigil (1).jar", "vigil (1).jar")
    case("in use", "Vigil-Mod-1.0-dev.1.jar", "Vigil-Mod-99.0.jar", used=True)
    case("another file", "Vigil-Mod-1.0-dev.1.jar", None, sum_="0" * 64)
    with zipfile.ZipFile(work / "strange.jar", "w") as jar:
        jar.writestr("fabric.mod.json", "{}")
    case("another mod", "Vigil-Mod-1.0-dev.1.jar", None, (work / "strange.jar").read_bytes())


def make_with(libraries: dict[str, bytes], out: Path) -> Path:
    make_mod.write(make_mod.entries(libraries, make_mod.vigils_version(), make_mod.minecrafts()), out)
    return out


# ── file ─────────────────────────────────────────────────────────────────────────────────────

def file(libraries: dict[str, bytes], work: Path) -> None:
    one, two = make_with(libraries, work / "one.jar"), make_with(libraries, work / "two.jar")
    check(one.read_bytes() == two.read_bytes(), "made twice, the file is the same")
    version, versions = make_mod.vigils_version(), make_mod.minecrafts()
    in_fabric, in_forge = make_mod.allowed(versions)
    check(in_fabric == ["1.8.9", "1.21.11", ">=26.1.2"] and in_forge == "[1.21.11],[26.1.2,)", f"where it may be loaded: {in_fabric}, {in_forge}")
    with zipfile.ZipFile(one) as jar:
        names = jar.namelist()
        check(jar.testzip() is None and len(names) == len(set(names)), "the file is whole")
        files = FILES | set(libraries)
        check(set(names) == files, f"what is in it: {', '.join(sorted(set(names) ^ files)) or 'as listed'}")
        check(names[0] == "META-INF/MANIFEST.MF", "Java's own description comes first")
        check(all(jar.read(name) == data for name, data in libraries.items()), f"this build's libraries: {', '.join(libraries)}")
        classes = {n[:-6].replace("/", "."): jar.read(n) for n in names if n.endswith(".class")}
        check(all(c[:4] == b"\xca\xfe\xba\xbe" and c[4:8] == b"\0\0\0\x34" for c in classes.values()), "Java 8's bytecode")
        fabric = json.loads(jar.read("fabric.mod.json"))
        check((fabric["id"], fabric["version"], fabric["environment"]) == ("vigil", version, "client"), f"Fabric: Vigil {version}")
        check(fabric["depends"]["minecraft"] == in_fabric, f"Fabric: Minecraft {', '.join(fabric['depends']['minecraft'])}")
        check(all(c in classes for c in fabric["entrypoints"]["client"]), "Fabric: the class it starts is there")
        check(b"net/fabricmc/api/ClientModInitializer" in classes["vigil.mod.Fabric"], "Fabric: and is one that Fabric can start")
        neo, newer = (tomllib.loads(jar.read(f"META-INF/{name}mods.toml").decode()) for name in ("neoforge.", ""))
        for loader, about in (("NeoForge", neo), ("Forge", newer)):
            check([(m["modId"], m["version"]) for m in about["mods"]] == [("vigil", version)], f"{loader}: Vigil {version}")
            needs = {d["modId"]: d["versionRange"] for d in about["dependencies"]["vigil"]}
            check(needs == {"minecraft": in_forge}, f"{loader}: Minecraft {needs.get('minecraft')}")
        check(sign_update.mods_key() == sign_update.accepted_key(), "the mod and Vigil.exe accept the same key")
        check(sign_update.accepted_key().encode() in classes["vigil.mod.Newer"], "and so does the class")
        check(b"Lnet/neoforged/fml/common/Mod;" in classes["vigil.mod.NeoForge"], "NeoForge: a class has its mark")
        forge = json.loads(jar.read("mcmod.info"))
        check([(m["modid"], m["version"], m["mcversion"]) for m in forge] == [("vigil", version, "1.8.9")], f"Forge 1.8.9: Vigil {version}")
        pack = json.loads(jar.read("pack.mcmeta"))["pack"]
        # (The game's own rule: whoever names a format below 82 has to name the range in the old way too, and none below 15.)
        check(pack["min_format"] == pack["pack_format"] == pack["supported_formats"][0] == 15 and pack["max_format"] == pack["supported_formats"][1] > 129,
              "the description of its resources, which Forge wants")
        check(b"Lnet/minecraftforge/fml/common/Mod;" in classes["vigil.mod.Forge"], "Forge: a class has its mark")
        for icon in (fabric["icon"], neo["mods"][0]["logoFile"], newer["mods"][0]["logoFile"], forge[0]["logoFile"].lstrip("/")):
            check(icon in names, f"the picture {icon}")


# ── loads ────────────────────────────────────────────────────────────────────────────────────

class Program:
    """A Java program with the mod; it lives until it is told to end."""

    all: list[subprocess.Popen] = []

    def __init__(self, java: str, jar: Path, data: Path) -> None:
        data.mkdir(parents=True, exist_ok=True)
        self.data = data
        # (Its own folder for Java's reports of crashes.)
        self.p = subprocess.Popen([java, "-Xmx128m", "-cp", str(jar), str(ROOT / "tests" / "mod" / "Start.java")], cwd=data,
                                  stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding="utf-8",
                                  errors="replace", env={**os.environ, "VIGIL_DATA_DIR": str(data)})
        self.all.append(self.p)
        self.lines: list[str] = []
        for line in self.p.stdout:
            self.lines.append(line.strip())
            if self.lines[-1] == "started":
                break
        self.started = "started" in self.lines

    def said(self) -> list[str]:
        return [x for x in self.lines if x.startswith("[Vigil]")]

    def end(self) -> bool:
        """Whether it lived until now and ended as it should."""
        out, _ = self.p.communicate("", timeout=30)
        return self.p.returncode == 0 and out.strip().endswith("ended")


def modules(pid: int) -> list[Path]:
    if MAC:
        said = subprocess.run(["lsof", "-p", str(pid), "-Fn"], capture_output=True, text=True).stdout
        return [Path(x[1:]) for x in said.splitlines() if x.startswith("n/")]
    if not WINDOWS:
        lines = Path(f"/proc/{pid}/maps").read_text(encoding="utf-8").splitlines()
        # (A file may be deleted while it is used.)
        return list({Path(x.split(None, 5)[5].removesuffix(" (deleted)")) for x in lines if "/" in x})
    k, ps = ctypes.WinDLL("kernel32"), ctypes.WinDLL("psapi")
    k.OpenProcess.restype, k.OpenProcess.argtypes = w.HANDLE, [w.DWORD, w.BOOL, w.DWORD]
    ps.EnumProcessModules.argtypes = [w.HANDLE, ctypes.POINTER(w.HMODULE), w.DWORD, ctypes.POINTER(w.DWORD)]
    ps.GetModuleFileNameExW.argtypes = [w.HANDLE, w.HMODULE, w.LPWSTR, w.DWORD]
    k.CloseHandle.argtypes = [w.HANDLE]
    process = k.OpenProcess(0x0410, False, pid)  # PROCESS_QUERY_INFORMATION | PROCESS_VM_READ
    all_, needed = (w.HMODULE * 1024)(), w.DWORD()
    ps.EnumProcessModules(process, all_, ctypes.sizeof(all_), ctypes.byref(needed))
    out, name = [], ctypes.create_unicode_buffer(1024)
    for m in all_[:min(1024, needed.value // ctypes.sizeof(w.HMODULE))]:
        ps.GetModuleFileNameExW(process, m, name, 1024)
        out.append(Path(name.value))
    k.CloseHandle(process)
    return out


def windows(pid: int) -> list[str]:
    """The visible windows of a program. (On Linux Vigil can open none.)"""
    if not WINDOWS:
        return []
    u, found = ctypes.WinDLL("user32"), []
    kind = ctypes.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)

    def look(hwnd: int, _: int) -> bool:
        owner, name = w.DWORD(), ctypes.create_unicode_buffer(256)
        u.GetWindowThreadProcessId(w.HWND(hwnd), ctypes.byref(owner))
        if owner.value == pid and u.IsWindowVisible(w.HWND(hwnd)):
            u.GetClassNameW(w.HWND(hwnd), name, 256)
            found.append(name.value)
        return True

    u.EnumWindows(kind(look), 0)
    return found


def place(data: Path, library: bytes) -> Path:
    return data / "mod" / hashlib.sha256(library).hexdigest()[:16] / FILE


def is_loaded(p: Program, file: Path) -> bool:
    return any(os.path.normcase(m) == os.path.normcase(file) for m in modules(p.p.pid))


def with_a_harmless_library(java: str, work: Path, inject: Path | None, container: bool) -> None:
    # Any library will do for what happens before Vigil: one of the system's own, which does nothing by itself.
    own = Path(os.environ["SystemRoot"]) / "System32" / "version.dll" if WINDOWS else Path("/lib/x86_64-linux-gnu/libz.so.1")
    if MAC:  # (whose own are not files)
        own = work / "harmless.dylib"
        subprocess.run(["cc", "-dynamiclib", "-x", "c", "-", "-o", str(own)], input=b"int harmless;", check=True)
    library = own.read_bytes()
    newer = library + b"\0" * 16
    jar, newer_jar = make(library, work / "harmless.jar"), make(newer, work / "newer.jar")
    data = work / "data"
    p = Program(java, jar, data)
    file = place(data, library)
    check(p.started and not p.said(), f"first: the mod starts ({p.lines})")
    check(file.is_file() and file.read_bytes() == library, "first: the library is on the disk")
    check([x.name for x in file.parent.iterdir()] == [FILE], "first: nothing else is beside it")
    check(is_loaded(p, file), "first: it is loaded")
    check(p.end(), "first: the program ends as it should")

    file.write_bytes(library[:1000])
    old, strange = data / "mod" / ("0" * 16) / FILE, data / "mod" / "notes" / "mine.txt"
    for x in (old, strange):
        x.parent.mkdir()
        x.write_bytes(b"x")
    p = Program(java, jar, data)
    check(p.started and is_loaded(p, file) and file.read_bytes() == library, "again: a damaged file is repaired")
    check(not old.parent.exists(), "again: the older version is gone")
    check(strange.is_file(), "again: what is not Vigil's stays")

    # (Two at the same moment, beside the one that runs.)
    both: list[Program] = []
    threads = [threading.Thread(target=lambda: both.append(Program(java, jar, data))) for _ in range(2)]
    for t in threads:
        t.start()
    for t in threads:
        t.join()
    check(len(both) == 2 and all(q.started and not q.said() and is_loaded(q, file) for q in both), "two: both load the same file")
    third = Program(java, newer_jar, data)
    check(third.started and not third.said() and is_loaded(third, place(data, newer)), "two: another version beside them loads its own")
    # (Linux lets go of a file that is used; who uses it keeps it.)
    check((file.is_file() or not WINDOWS) and all(is_loaded(q, file) for q in both), "two: and leaves theirs alone")
    check(all([q.end() for q in [p, *both, third]]), "two: all end as they should")
    p = Program(java, newer_jar, data)
    check(p.end() and not file.parent.exists(), "two: the old version is removed when nobody uses it")

    by_java(java, jar, work)
    if inject:
        by_program(java, jar, inject, work)
        by_program(java, make(b"no library", work / "wrong.jar"), inject, work, works=False)
        finds_games(java, jar, inject, work, container)

    fetched(java, library, newer, work)
    swapped(java, library, work)
    p = Program(java, make(b"MZ, and nothing more", work / "broken.jar"), work / "broken")
    check(p.started and len(p.said()) == 1 and "could not be loaded" in p.said()[0], f"broken: {p.said()}")
    check(p.end(), "broken: the program goes on")


def by_java(java: str, jar: Path, work: Path) -> None:
    """`-javaagent:`: Java starts Vigil before a game, and leaves other programs alone."""
    name = FILE.replace("libVigil-mod", "libVigil-start")
    out = work / "programs"
    for main in ("net.minecraft.client.main.Main", "some.other.Program"):
        package, _, simple = main.rpartition(".")
        source = out / f"{main.replace('.', '/')}.java"
        source.parent.mkdir(parents=True)
        # (Then a mod loader starts the mod as well.)
        source.write_text(f"package {package}; public class {simple} {{ public static void main(String[] a) throws Exception {{"
                          ' java.lang.reflect.Method load = Class.forName("vigil.mod.Library").getDeclaredMethod("load"); load.setAccessible(true);'
                          ' load.invoke(null); System.out.println("ended"); } }', encoding="utf-8")
        subprocess.run([str(Path(java).with_name("javac" + Path(java).suffix)), "-d", str(out), str(source)], check=True)
        data = work / f"by-java-{simple}"
        p = subprocess.run([java, "-Xmx128m", f"-javaagent:{jar}", "-cp", str(out), main, "--accessToken", "0"], capture_output=True, text=True,
                           env={**os.environ, "VIGIL_DATA_DIR": str(data)}, timeout=60)
        found = sorted(x.name for x in data.rglob("*") if x.is_file() and x.name != "loader") if data.is_dir() else []
        check(p.returncode == 0 and p.stdout.split() == ["ended"], f"by Java: {simple} runs to its end ({(p.stdout + p.stderr).strip()[-200:]})")
        wanted = name if simple == "Main" else FILE
        check(found == [wanted], f"by Java: {simple} has {found}, once")
        check("agent" not in p.stderr.lower(), "by Java: no warning about agents")


def by_program(java: str, jar: Path, inject: Path, work: Path, works: bool = True) -> None:
    """vigil-inject (Linux, macOS): brings Vigil into a program that runs."""
    data, source = work / f"by-program-{works}", work / "programs" / "Waits.java"
    source.write_text("public class Waits { public static void main(String[] a) throws Exception { System.in.read(); } }", encoding="utf-8")
    with subprocess.Popen([java, "-Xmx128m", str(source)], stdin=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
                          env={**os.environ, "VIGIL_DATA_DIR": str(data)}) as p:
        time.sleep(3)
        for turn in ("once", "twice"):  # (The second time there is nothing left to do.)
            asked = subprocess.run([str(inject), "--pid", str(p.pid), "--file", str(jar)], capture_output=True, text=True, timeout=90)
            said = (asked.stdout + asked.stderr).strip()
            check(asked.returncode == 0 and "is in the game" in said if works else "log says why" in said, f"by program: {turn} ({said})")
        found = [x.name for x in data.rglob("libVigil*")]
        check(found == [FILE.replace("libVigil-mod", "libVigil-start")], f"by program: {found}")
        check(p.poll() is None, "by program: the program goes on")
        said = p.communicate("\n", timeout=30)[1]
        check(p.returncode == 0, f"by program: it ends as it should ({said.strip()[-300:]})")


def finds_games(java: str, jar: Path, inject: Path, work: Path, container: bool) -> None:
    """vigil-inject without --pid: which programs it takes for a game, and how it comes into each."""
    out = work / "games"
    for main in ("net.minecraft.client.main.Main", "org.prismlauncher.EntryPoint"):
        package, _, simple = main.rpartition(".")
        source = out / f"{main.replace('.', '/')}.java"
        source.parent.mkdir(parents=True)
        source.write_text(f"package {package}; public class {simple} {{ public static void main(String[] a) throws Exception {{ System.in.read(); }} }}",
                          encoding="utf-8")
        subprocess.run([str(Path(java).with_name("javac" + Path(java).suffix)), "-d", str(out), str(source)], check=True)
    away = work / "outside"  # what a container does not show
    away.mkdir()
    shutil.copy(jar, away / "Vigil.jar")
    ways: list[tuple[str, list[str], list[str], str, bool]] = [
        ("Vanilla", [], ["-XX:+PerfDisableSharedMem"], "net.minecraft.client.main.Main", True),
        ("Prism Launcher", [], [], "org.prismlauncher.EntryPoint", True),
        ("a Java that lets nothing in", [], ["-XX:+DisableAttachMechanism"], "net.minecraft.client.main.Main", False),
    ]
    if container:  # as a launcher from Flatpak: other folders, and other numbers for the programs
        box = ["bwrap", "--dev-bind", "/", "/", "--tmpfs", "/tmp", "--tmpfs", str(away), "--bind", str(work / "data-games"), str(work / "data-games"),
               "--unshare-pid", "--proc", "/proc", "--die-with-parent"]
        ways.append(("a container", box, [], "net.minecraft.client.main.Main", True))
    for n, (what, before, options, main, works) in enumerate(ways):
        data = work / "data-games" / str(n)
        data.mkdir(parents=True)
        with subprocess.Popen([*before, java, "-Xmx128m", *options, "-cp", str(out), main, "--version", "26.4.1"], stdin=subprocess.PIPE,
                              stderr=subprocess.PIPE, text=True, env={**os.environ, "VIGIL_DATA_DIR": str(data)}) as p:
            time.sleep(3)
            began = time.monotonic()
            asked = subprocess.run([str(inject), "--file", str(away / "Vigil.jar")], capture_output=True, text=True, timeout=90)
            said = (asked.stdout + asked.stderr).strip()
            found = [x.name for x in data.rglob("libVigil*")]
            if works:
                check(asked.returncode == 0 and "is in the game" in said, f"{what}: {said}")
                check(found == [FILE.replace("libVigil-mod", "libVigil-start")], f"{what}: {found}")
            else:
                check(asked.returncode == 1 and "-javaagent:" in said and time.monotonic() - began < 10, f"{what}: says so at once ({said})")
                check(not found, f"{what}: and is left alone")
            check(p.poll() is None, f"{what}: the program goes on")
            said = p.communicate("\n", timeout=30)[1]
            check(p.returncode == 0, f"{what}: it ends as it should ({said.strip()[-300:]})")


def alone(java: str, dll: Path, work: Path) -> None:
    library = dll.read_bytes()
    p = Program(java, make(library, work / "vigil.jar"), work / "alone")
    file, log = place(p.data, library), p.data / "logs" / "vigil.log"
    check(p.started and not p.said() and is_loaded(p, file), "alone: Vigil is loaded")
    seen: set[str] = set()

    def read_until(words: str, seconds: float) -> str:
        until, text = time.monotonic() + seconds, ""
        while time.monotonic() < until and words not in text:
            seen.update(windows(p.p.pid))
            text = log.read_text(encoding="utf-8", errors="replace") if log.is_file() else ""
            time.sleep(0.25)
        return text

    check("waiting for the game to start" in read_until("waiting for the game to start", 20), "alone: it waits for the game")
    check("waiting for Minecraft class" not in read_until("waiting for Minecraft class", 3), "alone: and does nothing until then")
    p.p.stdin.write("g")
    p.p.stdin.flush()
    text = read_until("startup failed", 90)
    for _ in range(8):  # a message box would come now
        seen |= set(windows(p.p.pid))
        time.sleep(0.25)
    check(FILE in text, "alone: its log says where it was loaded from")
    check("Minecraft class was not found" in text, "alone: it gives up")
    check(not seen, f"alone: no window appears ({', '.join(sorted(seen)) or 'none'})")
    if WINDOWS:
        claim = published(p.p.pid)
        check(claim[2:] == ["failed", "mod", ""], f"alone: its claim says so ({claim})")
    check(is_loaded(p, file), "alone: Java keeps the library")
    check(p.end(), "alone: the program goes on")
    check(not list(p.data.glob("hs_err*")), "alone: Java reports no crash")


def published(pid: int) -> list[str]:
    k = ctypes.WinDLL("kernel32")
    k.OpenFileMappingW.restype, k.OpenFileMappingW.argtypes = w.HANDLE, [w.DWORD, w.BOOL, w.LPCWSTR]
    k.MapViewOfFile.restype = ctypes.c_void_p
    k.MapViewOfFile.argtypes = [w.HANDLE, w.DWORD, w.DWORD, w.DWORD, ctypes.c_size_t]
    k.UnmapViewOfFile.argtypes, k.CloseHandle.argtypes = [ctypes.c_void_p], [w.HANDLE]
    h = k.OpenFileMappingW(4, False, f"Local\\Vigil.RuntimeInfo.{pid}")
    if not h:
        return []
    view = k.MapViewOfFile(h, 4, 0, 0, 256)
    text = ctypes.string_at(view, 256).split(b"\0")[0].decode()
    k.UnmapViewOfFile(view)
    k.CloseHandle(h)
    return text.split("\n")


def loads(dll: Path, work: Path, java: str, inject: Path | None, container: bool) -> None:
    def part(of: Callable, *args: object) -> None:
        try:
            of(java, *args)
        except Exception as e:  # noqa: BLE001 (whatever it is, the other part goes on)
            check(False, f"{of.__name__} did not run to its end: {e!r}")

    parts = [threading.Thread(target=part, args=x) for x in ((with_a_harmless_library, work, inject, container), (alone, dll, work))]
    for t in parts:
        t.start()
    for t in parts:
        t.join()
    for p in Program.all:
        if p.poll() is None:
            p.kill()


def carried(mod: Path, linux: Path, macos: Path) -> None:
    """Vigil Inject for Linux has the mod's file inside. For macOS there is a disk image; what is in it, only a Mac can see (tests/inject/on_mac.py)."""
    jar, program = mod.read_bytes(), linux.read_bytes()
    check(program[:5] == b"\x7fELF\x02" and program[18:20] == b"\x3e\x00", f"{linux.name} is a program for Linux x64")
    check(program.count(jar) == 1, f"it carries {mod.name}")
    image = macos.read_bytes()
    # (Its end describes it: where the data is and how long it is, and where the list of its parts is.)
    end = image[-512:]
    data, long, parts, much = (int.from_bytes(end[at : at + 8], "big") for at in (24, 32, 216, 224))
    check(end[:4] == b"koly" and macos.suffix == ".dmg", f"{macos.name} is a disk image")
    check(data + long <= len(image) - 512 and image[parts : parts + much].lstrip().startswith(b"<?xml") and len(image) > 2_000_000, "and is whole")


def find_java(given: str | None) -> str | None:
    home, end = os.environ.get("JAVA_HOME"), ".exe" if WINDOWS else ""
    for java in (given, str(Path(home) / "bin" / f"java{end}") if home else None, shutil.which("java")):
        if java and Path(java).is_file():
            # (Oracle's installer puts a java.exe on the path that only starts the real one, as a second program.)
            said = subprocess.run([java, "-XshowSettings:properties", "-version"], capture_output=True, text=True, errors="replace").stderr
            real = re.search(r"java\.home = (.+)", said)
            java = str(Path(real[1].strip()) / "bin" / f"java{end}") if real else java
            if Path(java).is_file() and Path(java).with_name(f"javac{end}").is_file():
                return java
    for java in sorted(Path(os.environ.get("ProgramFiles", "C:/Program Files")).glob("Java/jdk*/bin/java.exe"), reverse=True):
        return str(java)
    return None


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("what", choices=["file", "loads", "carried"])
    ap.add_argument("--dll", type=Path)
    ap.add_argument("--so", type=Path)
    ap.add_argument("--dylib", type=Path)
    ap.add_argument("--work", type=Path, help="for file and loads")
    for given in ("--mod", "--linux", "--macos"):
        ap.add_argument(given, type=Path, help="with carried: a file as it is published")
    ap.add_argument("--java")
    ap.add_argument("--inject", type=Path, help="with loads, not on Windows: vigil-inject, which is tried as well")
    ap.add_argument("--container", action="store_true", help="with --inject on Linux: also into a game in a container (needs bwrap)")
    a = ap.parse_args()
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    if a.what == "carried":
        if None in (a.mod, a.linux, a.macos):
            ap.error("--mod, --linux and --macos")
        print(a.what, flush=True)
        carried(a.mod, a.linux, a.macos)
        print(f"{len(wrong)} WRONG" if wrong else "all as it must be")
        return 1 if wrong else 0
    if a.work is None:
        ap.error("--work")
    work = a.work.resolve()
    shutil.rmtree(work, ignore_errors=True)
    work.mkdir(parents=True)
    print(a.what, flush=True)
    library = a.dll if WINDOWS else a.dylib if MAC else a.so
    if a.what == "file":
        given = ((make_mod.WINDOWS, a.dll), (make_mod.LINUX, a.so), (make_mod.MAC, a.dylib))
        file({name: path.read_bytes() for name, path in given if path}, work)
    elif library is None:
        ap.error("the library for this system: --dll on Windows, --so on Linux, --dylib on macOS")
    else:
        java = find_java(a.java)
        if java is None:
            print("no JDK found: skipped")
            return 77
        loads(library.resolve(), work, java, a.inject and a.inject.resolve(), a.container)
    print(f"{len(wrong)} WRONG" if wrong else "all as it must be")
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main())
