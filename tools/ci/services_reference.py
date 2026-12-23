#!/usr/bin/env python3
"""The frozen C++ services reference (tests/fixtures/services-reference), as services_parity.py reads it.

The digest of a list of lines is FNV-1a 64 over each line's bytes followed by "\\n".
"""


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
