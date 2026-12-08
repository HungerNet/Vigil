#!/usr/bin/env python3
"""The frozen C++ services reference (RUST_PLAN P7A completion, P7A_COMPLETION_PLAN.md §3.3).

The C++ services were removed after the services switch. Before that, the last build that had them
(1.0-dev.23, 31e2d00) recorded what they produced on the generated sessions; this tool turns those
recordings into the committed reference (tests/fixtures/services-reference) and reads it back.

  freeze  --generate <dir> --switch <dir> --out <dir> [--full 100] [--full-identity 50]
      <generate>: VigilServices --generate --count 1000 --seed 20261130 of that build (script.txt,
                  expected.txt, requests.txt: the C++ services' results on every event)
      <switch>:   VigilServices --switch --count 1000 --seed 20261130 of that build (exit 0: every
                  quiescent identity session gave the same stream driven by the C++ service and by the
                  Rust service, one counting clock for both)
      writes sessions-1000-20261130.txt (one digest line per utilities session and per quiescent
      identity session), generated-<full>-20261130.{script,expected,requests}.txt.gz (the first
      sessions in full: the events, the C++ results, the requests) and
      identity-<full-identity>-20261130.{script,expected}.txt.gz (the first quiescent identity
      sessions in full).

  diff --reference <dir> --kind u|i --session N --stream <work>/regenerated-<u|i>-<N>
      the first line where a session VigilServices --reference regenerated differs from the frozen one
      (sessions in the reference in full only)

The digest of a list of lines is FNV-1a 64 over each line's bytes followed by "\\n" (the C++ twin is in
tools/services/services.cpp). Exit 0 written / identical, 1 a difference, 2 unreadable input.
"""

import argparse
import gzip
import os
import sys

SEED = 20261130


def fnv64(lines):
    h = 0xCBF29CE484222325
    for line in lines:
        for b in line + b"\n":
            h ^= b
            h = (h * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return h


def read_lines(path):
    with open(path, "rb") as f:
        data = f.read().replace(b"\r", b"")
    out = data.split(b"\n")
    if out and out[-1] == b"":
        out.pop()
    return out


def paired_sessions(script_path, expected_path):
    """{session: [(event, result)]} from a script and its results (comment lines skipped)."""
    events = [l for l in read_lines(script_path) if l and not l.startswith(b"#")]
    results = read_lines(expected_path)
    if len(events) != len(results):
        raise ValueError(f"{script_path}: {len(events)} events, {len(results)} results")
    sessions, current = {}, None
    for e, r in zip(events, results):
        if e.startswith(b"session "):
            if e != r:
                raise ValueError(f"session line {e!r} answered {r!r}")
            current = int(e.split(b" ")[1])
            sessions[current] = []
            continue
        if current is None:
            raise ValueError("an event before the first session")
        sessions[current].append((e, r))
    return sessions


def op(line):
    return line.split(b" ", 1)[0]


def utilities_part(pairs):
    """The utilities calls of a generated session: everything before its first identity event, the
    activity log's events left out (its clock is the wall clock; it is compared live, not frozen)."""
    out = []
    for e, r in pairs:
        if e.startswith(b"id."):
            break
        if e.startswith(b"act."):
            continue
        out.append((e, r))
    return out


def digest_line(kind, session, pairs):
    ev = fnv64([e for e, _ in pairs])
    rs = fnv64([r for _, r in pairs])
    return f"{kind} {session} {len(pairs)} {ev:016x} {rs:016x}"


def freeze(args):
    gen = paired_sessions(os.path.join(args.generate, "script.txt"), os.path.join(args.generate, "expected.txt"))
    sw = paired_sessions(os.path.join(args.switch, "switch-script.txt"), os.path.join(args.switch, "switch-expected.txt"))
    count = len(gen)
    os.makedirs(args.out, exist_ok=True)
    lines = [
        f"# Vigil services reference (RUST_PLAN P7A completion): the C++ services' results, frozen from {args.build}.",
        f"# u <session> <lines> <events> <results>: the utilities calls of VigilServices --generate --seed {SEED} (act.* left out)",
        f"# i <session> <lines> <events> <results>: a quiescent identity session of VigilServices --switch --seed {SEED}",
        "# <events>, <results>: FNV-1a 64 of the lines, each followed by a newline (tools/ci/services_reference.py)",
    ]
    for s in sorted(gen):
        lines.append(digest_line("u", s, utilities_part(gen[s])))
    quiescent = [s for s in sorted(sw) if s % 2 == 0]
    for s in quiescent:
        lines.append(digest_line("i", s, sw[s]))
    with open(os.path.join(args.out, f"sessions-{count}-{SEED}.txt"), "w", encoding="ascii", newline="\n") as f:
        f.write("\n".join(lines) + "\n")

    # The first sessions in full: the events with the C++ results and the requests.
    req = {}
    current = None
    for l in read_lines(os.path.join(args.generate, "requests.txt")):
        if l.startswith(b"session "):
            current = int(l.split(b" ")[1])
            req[current] = []
        elif l:
            req[current].append(l)

    def gz(name, rows):
        with open(os.path.join(args.out, name), "wb") as raw:
            with gzip.GzipFile(filename="", mode="wb", compresslevel=9, fileobj=raw, mtime=0) as f:
                f.write(b"".join(r + b"\n" for r in rows))

    script, expected, requests = [], [], []
    for s in range(min(args.full, count)):
        script.append(b"session %d" % s)
        expected.append(b"session %d" % s)
        requests.append(b"session %d" % s)
        script += [e for e, _ in gen[s]]
        expected += [r for _, r in gen[s]]
        requests += req.get(s, [])
    gz(f"generated-{args.full}-{SEED}.script.txt.gz", script)
    gz(f"generated-{args.full}-{SEED}.expected.txt.gz", expected)
    gz(f"generated-{args.full}-{SEED}.requests.txt.gz", requests)
    script, expected = [], []
    for s in quiescent[: args.full_identity]:
        script.append(b"session %d" % s)
        expected.append(b"session %d" % s)
        script += [e for e, _ in sw[s]]
        expected += [r for _, r in sw[s]]
    gz(f"identity-{args.full_identity}-{SEED}.script.txt.gz", script)
    gz(f"identity-{args.full_identity}-{SEED}.expected.txt.gz", expected)
    print(f"froze {count} utilities sessions and {len(quiescent)} quiescent identity sessions "
          f"({sum(len(utilities_part(gen[s])) for s in gen)} and {sum(len(sw[s]) for s in quiescent)} lines); "
          f"{args.full} generated and {args.full_identity} identity sessions in full")
    return 0


def diff(args):
    """The first line where a regenerated session (VigilServices --reference writes
    regenerated-<u|i>-<n>.{script,expected}.txt) differs from the frozen session, when that session is
    in the reference in full."""
    import glob

    kind = "generated" if args.kind == "u" else "identity"
    files = {}
    for path in glob.glob(os.path.join(args.reference, f"{kind}-*.txt.gz")):
        part = os.path.basename(path)[: -len(".txt.gz")].rsplit(".", 1)[1]
        with gzip.open(path, "rb") as f:
            data = f.read().replace(b"\r", b"").split(b"\n")
        files[part] = [l for l in data if l and not l.startswith(b"#")]
    if "script" not in files or "expected" not in files:
        print(f"no full {kind} sessions in {args.reference}")
        return 2
    frozen, current = [], None
    for e, r in zip(files["script"], files["expected"]):
        if e.startswith(b"session "):
            current = int(e.split(b" ")[1])
            continue
        if current == args.session:
            frozen.append((e, r))
    if args.kind == "u":
        frozen = utilities_part(frozen)
    if not frozen:
        print(f"session {args.session} is not in the reference in full (only its digest line is)")
        return 2
    mine = [(e, r) for e, r in zip(read_lines(args.stream + ".script.txt")[1:], read_lines(args.stream + ".expected.txt")[1:])]
    for n, (a, b) in enumerate(zip(frozen, mine), 1):
        if a != b:
            print(f"line {n}:\n  frozen event  {a[0][:300]!r}\n  frozen C++    {a[1][:300]!r}\n"
                  f"  this event    {b[0][:300]!r}\n  this result   {b[1][:300]!r}")
            return 1
    if len(frozen) != len(mine):
        print(f"the frozen session has {len(frozen)} lines, this one {len(mine)}")
        return 1
    print("identical")
    return 0


def main():
    p = argparse.ArgumentParser()
    sub = p.add_subparsers(dest="cmd", required=True)
    d = sub.add_parser("diff")
    d.add_argument("--reference", required=True)
    d.add_argument("--kind", choices=["u", "i"], required=True)
    d.add_argument("--session", type=int, required=True)
    d.add_argument("--stream", required=True, help="the regenerated files without .script.txt/.expected.txt")
    f = sub.add_parser("freeze")
    f.add_argument("--generate", required=True)
    f.add_argument("--switch", required=True)
    f.add_argument("--out", required=True)
    f.add_argument("--build", default="1.0-dev.23 (31e2d00)")
    f.add_argument("--full", type=int, default=100)
    f.add_argument("--full-identity", type=int, default=50)
    args = p.parse_args()
    try:
        return freeze(args) if args.cmd == "freeze" else diff(args)
    except (OSError, ValueError) as e:
        print(f"services_reference: {e}")
        return 2


if __name__ == "__main__":
    sys.exit(main())
