#!/usr/bin/env python3
"""Services parity (RUST_PLAN P6; since the P7A completion against the C++ services' frozen results).

The C++ services were removed after the services switch; what they produced on the generated sessions
is frozen in tests/fixtures/services-reference (tools/ci/services_reference.py). This check replays the
frozen sessions in full — the events (free-running identity interleavings included) with the C++
results and requests — through the Rust services:

  1. the full files agree with the digest lines of sessions-*.txt (the reference is one recording);
  2. vigil-services run <script> (the Rust services natively): every result line identical, and the
     requests the Rust state machine computed (every id.begin result) equal the C++ requests, in order,
     per session — "network behavior identical (requests logged)" (RUST_PLAN §7 P6);
  3. VigilServices --replay <script> <expected> (through the C ABI, the DLL's handle): identical.

The product path — the same generated sessions regenerated through the DLL's clients, driver and
threaded Rust identity service — is CTest services_mode (VigilServices --reference).

  python tools/ci/services_parity.py --cpp build/Release/VigilServices.exe \\
      --rust rust/target/release/vigil-services.exe --reference tests/fixtures/services-reference --work services-parity

Exit 0 identical, 1 a difference, 2 a tool failed.
"""

import argparse
import glob
import gzip
import os
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import services_reference  # noqa: E402


def run(cmd):
    r = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    return r.returncode, r.stdout.decode("utf-8", "replace")


def lines(path):
    with open(path, "rb") as f:
        data = f.read().replace(b"\r", b"")
    out = data.split(b"\n")
    if out and out[-1] == b"":
        out.pop()
    return out


def unpack(ref, pattern, work):
    """The frozen full files named by `pattern` (…{part}.txt.gz), unpacked into `work`: {part: path}."""
    out = {}
    for path in glob.glob(os.path.join(ref, pattern)):
        name = os.path.basename(path)[: -len(".gz")]
        dest = os.path.join(work, name)
        with gzip.open(path, "rb") as src, open(dest, "wb") as dst:
            dst.write(src.read())
        out[name.rsplit(".", 2)[1]] = dest
    return out


def digests(ref):
    path = glob.glob(os.path.join(ref, "sessions-*.txt"))
    if len(path) != 1:
        raise ValueError(f"expected one sessions-*.txt in {ref}")
    out = {}
    for l in lines(path[0]):
        if not l or l.startswith(b"#"):
            continue
        k, s, rest = l.split(b" ", 2)
        out[(k.decode(), int(s))] = l.decode()
    return out


def check_set(label, files, kind, frozen, args):
    script, expected = files["script"], files["expected"]
    sessions = services_reference.paired_sessions(script, expected)
    # 1. The full files are the recording the digest lines describe.
    for s, pairs in sessions.items():
        part = services_reference.utilities_part(pairs) if kind == "u" else pairs
        want = frozen.get((kind, s))
        got = services_reference.digest_line(kind, s, part)
        if want != got:
            print(f"REFERENCE INCONSISTENT ({label}, session {s}): the full file gives\n  {got}\nthe digest file has\n  {want}")
            return 1
    # 2. Natively.
    rust_out = os.path.join(args.work, f"{label}.rust.txt")
    code, out = run([args.rust, "run", script, rust_out])
    if code != 0:
        print(out.strip())
        print(f"vigil-services run failed on {label}")
        return 2
    want, got = lines(expected), lines(rust_out)
    events = [l for l in lines(script) if l and not l.startswith(b"#")]
    if want != got:
        for i, (a, b) in enumerate(zip(want, got)):
            if a != b:
                ev = events[i] if i < len(events) else b""
                print(f"DIFFERENCE ({label}) at result {i + 1}:\n  event {ev[:300]!r}\n  C++   {a[:300]!r}\n  Rust  {b[:300]!r}")
                break
        else:
            print(f"DIFFERENCE ({label}): {len(want)} C++ results, {len(got)} Rust results")
        return 1
    # The requests: what the C++ service sent and what the Rust state computed.
    if "requests" in files:
        cpp_req, rust_req, session = {}, {}, None
        for l in lines(files["requests"]):
            if l.startswith(b"session "):
                session = l
                cpp_req[session] = []
            elif l:
                cpp_req[session].append(l)
        for l in got:
            if l.startswith(b"session "):
                session = l
                rust_req[session] = []
            elif l.startswith(b"id.begin "):
                url = l.split(b" ")[1]
                rust_req[session].append(b"" if url == b"-" else bytes.fromhex(url.decode()))
        if cpp_req != rust_req:
            for s in sorted(set(cpp_req) | set(rust_req)):
                if cpp_req.get(s) != rust_req.get(s):
                    print(f"REQUESTS DIFFER ({label}) in {s.decode()}:\n  C++  {cpp_req.get(s, [])[:5]}\n  Rust {rust_req.get(s, [])[:5]}")
                    break
            return 1
        total = sum(len(v) for v in cpp_req.values())
        mojang = sum(1 for v in cpp_req.values() for u in v if b"sessionserver" in u)
        print(f"{label}: {total} requests identical in order and bytes (Mojang {mojang}, Bordic {total - mojang})")
    # 3. Through the ABI.
    code, out = run([args.cpp, "--replay", script, expected])
    print(out.strip())
    if code != 0:
        print(f"VigilServices --replay failed on {label}")
        return 1 if code == 1 else 2
    print(f"{label}: {len(sessions)} sessions, {len(events) - len(sessions)} events: identical natively and through the ABI")
    return 0


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--cpp", required=True, help="VigilServices.exe")
    p.add_argument("--rust", required=True, help="vigil-services.exe")
    p.add_argument("--reference", required=True, help="tests/fixtures/services-reference")
    p.add_argument("--work", required=True)
    args = p.parse_args()
    os.makedirs(args.work, exist_ok=True)
    try:
        frozen = digests(args.reference)
        generated = unpack(args.reference, "generated-*.txt.gz", args.work)
        identity = unpack(args.reference, "identity-*.txt.gz", args.work)
        if set(generated) != {"script", "expected", "requests"} or set(identity) != {"script", "expected"}:
            print(f"the reference is incomplete: {sorted(generated)} {sorted(identity)}")
            return 2
        rc = check_set("generated", generated, "u", frozen, args)
        if rc == 0:
            rc = check_set("identity", identity, "i", frozen, args)
    except (OSError, ValueError) as e:
        print(f"services_parity: {e}")
        return 2
    if rc == 0:
        print("SERVICES PARITY: the Rust services reproduce the C++ services' frozen results on every event and every request")
    else:
        print("SERVICES PARITY: the Rust services differ from the C++ services' frozen results")
    return rc


if __name__ == "__main__":
    sys.exit(main())
