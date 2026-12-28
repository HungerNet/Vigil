"""Repository checks run by .github/workflows/validate.yml (docs/RELEASE_PROCESS.md).

    python tools/ci/validate_repo.py metadata [--github-output FILE]
        version.yaml is well formed and has a changelog entry for the version.
        Writes version, run, tag and asset name to FILE (GitHub step outputs).
    python tools/ci/validate_repo.py release-body --output FILE
        Writes the current version's changelog entry from version.yaml as Markdown.
    python tools/ci/validate_repo.py links
        Every relative link in the repository's Markdown files points at an existing file.
    python tools/ci/validate_repo.py golden
        The golden trace and its expected outcome exist and are well formed.
    python tools/ci/validate_repo.py engine-globals
        The detection engine owns no global state: in rust/crates/vigil-detection no
        static is mutable (static mut, an atomic, a lock or a cell, a thread_local), and the crate
        depends only on the format crate, so it cannot reach the settings registry: every value comes
        in through its EngineConfig.
    python tools/ci/validate_repo.py discord
        Vigil has its application on Discord (docs/RELEASE_PROCESS.md, section 8). Only a release needs it.

Standard library only. Exit code 1 with one line per problem when a check fails.
"""
import json
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
VERSION_RE = re.compile(r"^\d+\.\d+(?:\.\d+)?(?:-(?:dev|alpha|beta|rc)\.\d+)?$")


def fail(problems):
    for p in problems:
        print(f"::error::{p}")
    return 1 if problems else 0


def read_version():
    text = (ROOT / "version.yaml").read_text(encoding="utf-8")
    m = re.search(r"(?m)^version:\s*'?([^'\r\n]+)'?\s*$", text)
    run = re.search(r"(?m)^run:\s*(\w+)\s*$", text)
    return text, (m.group(1).strip() if m else ""), (run.group(1).strip().lower() if run else "")


def asset_name(version):
    # Windows- and URL-safe: GitHub turns spaces in asset names into dots.
    return f"Vigil-Inject-{version}-windows.exe"


def mod_asset_name(version):
    return f"Vigil-Mod-{version}.jar"


def check_metadata(github_output):
    problems = []

    text, version, run = read_version()

    if not version:
        problems.append("version.yaml has no version")
    elif not VERSION_RE.match(version):
        problems.append(
            f"version '{version}' is not in the form 1.0-dev.N, 1.0-alpha.N, 1.0-beta.N, 1.0-rc.N or 1.0[.N]"
        )

    if run not in ("true", "false"):
        problems.append("version.yaml 'run' must be true or false")

    m = re.search(r"(?ms)^description:\s*\|\s*\n(.*)$", text)
    if not m or not m.group(1).strip():
        problems.append("version.yaml description is empty")

    if github_output:
        with open(github_output, "a", encoding="utf-8") as out:
            out.write(
                f"version={version}\n"
                f"run={run}\n"
                f"tag={version}\n"
                f"asset={asset_name(version)}\n"
                f"mod_asset={mod_asset_name(version)}\n"
            )

    print(f"version {version}, run={run}, assets {asset_name(version)}, {mod_asset_name(version)}")
    return problems

def make_release_body():
    text, version, _ = read_version()

    m = re.search(
        r"(?ms)^description:\s*\|\s*\n(.*)$",
        text
    )

    if not m:
        raise ValueError("version.yaml has no description")

    body = m.group(1).rstrip()

    return f"## Vigil {version}\n\n{body}\n"

def check_links():
    problems = []
    link = re.compile(r"\]\(([^)\s]+)\)")
    for md in ROOT.rglob("*.md"):
        if any(part in (".git", "build", "node_modules") for part in md.parts):
            continue
        text = md.read_text(encoding="utf-8", errors="replace")
        # Ignore code blocks: links inside them are examples.
        text = re.sub(r"```.*?```", "", text, flags=re.S)
        for target in link.findall(text):
            if re.match(r"^[a-z]+:", target) or target.startswith("#") or target.startswith("mailto:"):
                continue
            path = target.split("#", 1)[0]
            if not path:
                continue
            resolved = (md.parent / path).resolve()
            if not resolved.exists():
                problems.append(f"{md.relative_to(ROOT)}: broken link '{target}'")
    print(f"checked links in {sum(1 for _ in ROOT.rglob('*.md'))} Markdown files")
    return problems


def check_golden():
    problems = []
    trace = ROOT / "tests" / "traces" / "golden-arena.vtrace"
    expect = ROOT / "tests" / "traces" / "golden-arena.expect.json"
    if not trace.exists() or not expect.exists():
        return ["golden trace or its expectation is missing (tests/traces)"]
    with open(trace, encoding="utf-8") as f:
        header = json.loads(f.readline())
        frames = sum(1 for line in f if line.strip())
    if header.get("kind") != "vigil-trace":
        problems.append("golden trace header is not a vigil-trace")
    outcome = json.loads(expect.read_text(encoding="utf-8"))
    if outcome.get("kind") != "vigil-outcome":
        problems.append("golden expectation is not a vigil-outcome")
    elif outcome.get("frames") != frames:
        problems.append(f"golden expectation covers {outcome.get('frames')} frames, the trace has {frames}")
    print(f"golden trace: {frames} frames")
    return problems


STATIC_RE = re.compile(r"\bstatic\s+(mut\s+)?(\w+)\s*:\s*([^=;]*)|\b(thread_local|lazy_static)\s*!")
MUTABLE_RE = re.compile(r"\b(Atomic\w+|Mutex|RwLock|Condvar|Cell|RefCell|UnsafeCell|OnceCell|OnceLock|LazyCell|LazyLock|Once)\b")
# Statics written once with a value that depends on nothing.
CONSTANT_STATICS = {("rust/crates/vigil-detection/src/track.rs", "EMPTY")}
ENGINE_DEPENDENCIES = {"vigil-formats"}


def strip_comments(text):
    """The Rust source without its // comments (line numbers kept)."""
    return re.sub(r"//[^\n]*", "", text)


def check_engine_globals():
    problems = []
    crate = ROOT / "rust" / "crates" / "vigil-detection"
    files = sorted((crate / "src").rglob("*.rs"))
    if not files:
        problems.append("rust/crates/vigil-detection/src holds no Rust source: nothing was checked")
    for path in files:
        rel = path.relative_to(ROOT).as_posix()
        code = strip_comments(path.read_text(encoding="utf-8"))
        for m in STATIC_RE.finditer(code):
            mut, name, kind, macro = m.groups()
            if macro or ((mut or MUTABLE_RE.search(kind)) and (rel, name) not in CONSTANT_STATICS):
                n = code.count("\n", 0, m.start()) + 1
                problems.append(f"{rel}:{n}: mutable static state in the engine ({macro or name})")
    manifest = (crate / "Cargo.toml").read_text(encoding="utf-8")
    section = re.search(r"(?ms)^\[dependencies\]\s*$(.*?)(?=^\[|\Z)", manifest)
    names = set(re.findall(r"(?m)^([\w-]+)\s*[=.]", section.group(1))) if section else set()
    for name in sorted(names - ENGINE_DEPENDENCIES):
        problems.append(f"rust/crates/vigil-detection/Cargo.toml: the engine depends on {name} (only {', '.join(sorted(ENGINE_DEPENDENCIES))}: "
                        "settings come in through EngineConfig)")
    print(f"engine globals: checked {len(files)} files under rust/crates/vigil-detection/src")
    return problems


def check_discord():
    """A release has an application to show on Discord: without one its switch would do nothing."""
    source = "rust/crates/vigil-runtime/src/discord.rs"
    m = re.search(r'(?m)^const APPLICATION_ID: &str = "(\d*)";$', (ROOT / source).read_text(encoding="utf-8"))
    if m and re.fullmatch(r"\d{17,20}", m.group(1)):
        print(f"discord: application {m.group(1)}")
        return []
    return [f"{source}: APPLICATION_ID is not the number of a Discord application (docs/RELEASE_PROCESS.md, section 8)"]


def main(argv):
    if len(argv) < 2:
        print(__doc__)
        return 2
    cmd = argv[1]
    if cmd == "metadata":
        out = argv[argv.index("--github-output") + 1] if "--github-output" in argv else None
        return fail(check_metadata(out))
    if cmd == "release-body":
        if "--output" not in argv:
            print("release-body requires --output FILE")
            return 2
        output = pathlib.Path(argv[argv.index("--output") + 1])
        try:
            output.write_text(make_release_body(), encoding="utf-8")
        except (OSError, ValueError) as error:
            print(f"::error::{error}")
            return 1
        print(f"release body written to {output}")
        return 0
    if cmd == "links":
        return fail(check_links())
    if cmd == "golden":
        return fail(check_golden())
    if cmd == "engine-globals":
        return fail(check_engine_globals())
    if cmd == "discord":
        return fail(check_discord())
    print(__doc__)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv))
