"""Checks compatibility.json, which Vigil and vigilclient.com read (docs/COMPATIBILITY.md).

    python tools/ci/compatibility.py [FILE]     says what is wrong with it, one line each; exit code 1 then
    python tools/ci/compatibility.py --test     the checks themselves: each mistake below must be found

Standard library only.
"""
import copy
import datetime
import json
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
VIGIL = re.compile(r"\d+\.\d+(\.\d+)?(-(dev|alpha|beta|rc)\.\d+)?")
TEXT_LIMIT = 200
# What each part has to have, and what it may have.
KEYS = {
    "file": ("schema updated about support testing editions systems loaders clients minecraft checks issues combinations", ""),
    "support": ("name text", ""), "testing": ("name rank text", ""), "editions": ("name file text systems", ""),
    "edition's system": ("support", "file note"), "systems": ("name", ""), "loaders": ("name", ""), "clients": ("name support", "note"),
    "minecraft": ("version support checks", "note"), "issue": ("text", "editions systems minecraft clients loaders since fixedIn"),
    "combination": ("minecraft client loader edition support", "since until testing note"), "test": ("level", "vigil date note"),
}


def no_twice(pairs):
    keys = [k for k, _ in pairs]
    twice = {k for k in keys if keys.count(k) > 1}
    if twice:
        raise ValueError(f"the same name twice in one place: {', '.join(sorted(twice))}")
    return dict(pairs)


def problems_in(text, played):
    """What is wrong with the file. `played`: the versions of Minecraft that Vigil's code enters."""
    try:
        doc = json.loads(text, object_pairs_hook=no_twice)
    except ValueError as e:
        return [f"not valid JSON: {e}"]
    out = []

    def keys(kind, what, value):
        must, may = (set(k.split()) for k in KEYS[kind])
        if not isinstance(value, dict):
            out.append(f"{what}: must be an object")
            return False
        out.extend(f"{what}: \"{k}\" is missing" for k in sorted(must - set(value)))
        out.extend(f"{what}: \"{k}\" is not known here" for k in sorted(set(value) - must - may))
        for k in ("text", "note"):
            if k in value and not (isinstance(value[k], str) and 0 < len(value[k]) <= TEXT_LIMIT):
                out.append(f"{what}: \"{k}\" must be a text of at most {TEXT_LIMIT} characters")
        return must <= set(value)

    def one_of(what, value, known):
        if value not in known:
            out.append(f"{what}: \"{value}\" is none of: {', '.join(known)}")
        return value in known

    def version(what, value):
        if not (isinstance(value, str) and VIGIL.fullmatch(value)):
            out.append(f"{what}: \"{value}\" is not a version of Vigil such as 1.0-dev.45")

    def date(what, value):
        try:
            datetime.date.fromisoformat(value)
        except (TypeError, ValueError):
            out.append(f"{what}: \"{value}\" is not a date such as 2026-12-24")

    if not keys("file", "the file", doc):
        return out
    if doc["schema"] != 1:
        out.append("the file: \"schema\" must be 1; Vigil ignores a file of another one")
    date("updated", doc["updated"])
    whole = [keys(part, f"{part}.{k}", v) for part in ("support", "testing", "editions", "systems", "loaders", "clients") for k, v in doc[part].items()]
    whole += [keys("minecraft", f"minecraft {v.get('version', '?')}", v) for v in doc["minecraft"]]
    if not all(whole):
        return out
    support, systems = list(doc["support"]), list(doc["systems"])
    for name, e in doc["editions"].items():
        if set(e["systems"]) != set(systems):
            out.append(f"editions.{name}: must name each system once: {', '.join(systems)}")
        for s, v in e["systems"].items():
            if keys("edition's system", f"editions.{name}, {s}", v):
                one_of(f"editions.{name}, {s}", v["support"], support)
    for name, c in doc["clients"].items():
        one_of(f"clients.{name}", c["support"], support)
    for v in doc["minecraft"]:
        one_of(f"minecraft {v['version']}", v["support"], support)
        one_of(f"minecraft {v['version']}, checks", v["checks"], list(doc["checks"]))

    versions = [v["version"] for v in doc["minecraft"] if v["support"] == "supported"]
    if sorted(versions) != sorted(played):
        out.append(f"minecraft: supported here are {', '.join(sorted(versions))}, but Vigil's code enters {', '.join(sorted(played))}")
    clients = [k for k, c in doc["clients"].items() if c["support"] == "supported"]
    wanted = [(v, c, l, e) for v in versions for c in clients for l in doc["loaders"] for e in doc["editions"]]
    seen = []
    for n, c in enumerate(doc["combinations"]):
        what = " / ".join(str(c.get(k, "?")) for k in ("minecraft", "client", "loader", "edition")) if isinstance(c, dict) else f"combination {n + 1}"
        if not keys("combination", what, c):
            continue
        key = (c["minecraft"], c["client"], c["loader"], c["edition"])
        if key in seen:
            out.append(f"{what}: is there twice")
        elif key not in wanted:
            out.append(f"{what}: one of these four is not known or not supported")
        seen.append(key)
        one_of(what, c["support"], support)
        for k in ("since", "until"):
            if k in c:
                version(f"{what}, {k}", c[k])
        if (c["support"] == "supported") != bool(c.get("testing")):
            out.append(f"{what}: what is supported needs \"testing\", and nothing else may have it")
        if c["support"] == "supported" and "since" not in c:
            out.append(f"{what}: \"since\" is missing")
        for s, t in (c.get("testing") or {}).items():
            here = f"{what}, {s}"
            one_of(here, s, systems)
            if not keys("test", here, t) or not one_of(here, t["level"], list(doc["testing"])):
                continue
            if t["level"] != "untested" and "date" not in t:
                out.append(f"{here}: \"date\" is missing")
            if t["level"] == "broken" and "note" not in t:
                out.append(f"{here}: \"note\" has to say what does not work")
            if "date" in t:
                date(here, t["date"])
            if "vigil" in t:
                version(here, t["vigil"])
    out.extend(f"{' / '.join(k)}: is missing" for k in wanted if k not in seen)
    for n, i in enumerate(doc["issues"]):
        what = f"issue {n + 1}"
        if not keys("issue", what, i):
            continue
        for k, known in (("editions", doc["editions"]), ("systems", systems), ("minecraft", versions), ("clients", doc["clients"]), ("loaders", doc["loaders"])):
            for v in i.get(k, []):
                one_of(f"{what}, {k}", v, list(known))
        for k in ("since", "fixedIn"):
            if k in i:
                version(f"{what}, {k}", i[k])
    return out


def played_versions():
    code = (ROOT / "rust/crates/vigil-handshake/src/score.rs").read_text(encoding="utf-8")
    return re.findall(r'"([^"]+)"', re.search(r"pub const SUPPORTED: [^=]+= \[([^\]]+)\]", code)[1])


def test(text, played):
    """Each of these mistakes must be found, by a line that has the word."""
    def of(doc, **key):
        return next(c for c in doc["combinations"] if all(c[k] == v for k, v in key.items()))
    fabric = {"minecraft": "26.4.1", "client": "vanilla", "loader": "fabric", "edition": "inject"}
    mistakes = [
        ("verifed", lambda d: of(d, **fabric)["testing"]["windows"].update(level="verifed")),
        ("levle", lambda d: of(d, **fabric)["testing"]["windows"].update(levle="verified")),
        ("not a date", lambda d: of(d, **fabric)["testing"]["windows"].update(date="24.12.2026")),
        ("date\" is missing", lambda d: of(d, **fabric)["testing"]["windows"].pop("date")),
        ("not a version of Vigil", lambda d: of(d, **fabric)["testing"]["windows"].update(vigil="dev 45")),
        ("what does not work", lambda d: of(d, minecraft="26.4", client="lunar", edition="mod", loader="fabric")["testing"].update(windows={"level": "broken", "date": "2026-12-24"})),
        ("is missing", lambda d: d["combinations"].remove(of(d, **fabric))),
        ("there twice", lambda d: d["combinations"].append(of(d, **fabric))),
        ("not known or not supported", lambda d: d["combinations"].append({**of(d, **fabric), "client": "dawn"})),
        ("Vigil's code enters", lambda d: d["minecraft"].append({"version": "26.5", "support": "supported", "checks": "trial"})),
        ("needs \"testing\"", lambda d: of(d, **fabric).pop("testing")),
        ("schema", lambda d: d.update(schema=2)),
        ("at most", lambda d: d["issues"][0].update(text="x" * 201)),
        ("is none of", lambda d: d["issues"][0].update(minecraft=["1.7"])),
    ]
    missed = []
    for word, make in mistakes:
        doc = copy.deepcopy(json.loads(text))
        make(doc)
        found = problems_in(json.dumps(doc), played)
        if not any(word in p for p in found):
            missed.append(f"the mistake \"{word}\" was not found: {found[:3]}")
    if not any("twice" in p for p in problems_in(text.replace('"schema": 1,', '"schema": 1, "schema": 1,', 1), played)):
        missed.append("a name that is there twice was not found")
    return missed


def main(args):
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    testing = "--test" in args
    files = [a for a in args if a != "--test"]
    text = pathlib.Path(files[0] if files else ROOT / "compatibility.json").read_text(encoding="utf-8")
    problems = test(text, played_versions()) if testing else problems_in(text, played_versions())
    for p in problems:
        print(f"::error::{p}")
    if not problems:
        print("compatibility.json: every mistake is found" if testing else "compatibility.json is all right")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
