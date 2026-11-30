#!/usr/bin/env python3
"""Services parity (RUST_PLAN P6, P6_PLAN.md V3-V4): the C++ services and the native Rust services agree.

  1. VigilServices --generate <work> --count N: N generated sessions through the real C++ services
     (utilities through the mirrors the DLL uses; the identity service with its worker thread, a
     scripted fetcher and a tap). It writes the events (script.txt), the C++ results (expected.txt)
     and every URL the C++ identity service requested (requests.txt), and itself requires the Rust
     services behind the C ABI to return the same results (the DLL's shadow path).
  2. vigil-services run script.txt rust.txt: the same events through the Rust services natively.
  3. rust.txt must equal expected.txt byte for byte, and the requests the Rust state machine computed
     (every id.begin result) must equal the requests the C++ service made, in order, per session:
     "network behavior identical (requests logged)" (RUST_PLAN §7 P6).

  python tools/ci/services_parity.py --cpp build/Release/VigilServices.exe \
      --rust rust/target/release/vigil-services.exe --work services-parity [--count 1000] [--seed S]

Exit 0 identical, 1 a difference, 2 a tool failed.
"""

import argparse
import collections
import os
import subprocess
import sys


def run(cmd):
    r = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    return r.returncode, r.stdout.decode("utf-8", "replace")


def lines(path):
    with open(path, "rb") as f:
        return f.read().replace(b"\r", b"").split(b"\n")


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--cpp", required=True, help="VigilServices.exe")
    p.add_argument("--rust", required=True, help="vigil-services.exe")
    p.add_argument("--work", required=True)
    p.add_argument("--count", type=int, default=1000)
    p.add_argument("--seed", type=int, default=20261130)
    args = p.parse_args()
    os.makedirs(args.work, exist_ok=True)

    code, out = run([args.cpp, "--generate", args.work, "--count", str(args.count), "--seed", str(args.seed)])
    print(out.strip())
    if code != 0:
        print("VigilServices --generate failed: the C++ and Rust services already differ through the ABI, or a worker stuck")
        return 1 if code == 1 else 2

    script = os.path.join(args.work, "script.txt")
    rust_out = os.path.join(args.work, "rust.txt")
    code, out = run([args.rust, "run", script, rust_out])
    if code != 0:
        print(out.strip())
        print("vigil-services run failed")
        return 2

    want, got = lines(os.path.join(args.work, "expected.txt")), lines(rust_out)
    events = [l for l in lines(script) if l and not l.startswith(b"#")]
    if want != got:
        for i, (a, b) in enumerate(zip(want, got)):
            if a != b:
                ev = events[i] if i < len(events) else b""
                print(f"DIFFERENCE at result {i + 1}:\n  event {ev[:300]!r}\n  C++   {a[:300]!r}\n  Rust  {b[:300]!r}")
                break
        else:
            print(f"DIFFERENCE: {len(want)} C++ results, {len(got)} Rust results")
        print("SERVICES PARITY: the native Rust services differ from the C++ services")
        return 1

    # The requests: what the C++ service sent (its fetcher's log) and what the Rust state computed.
    cpp_req, rust_req = collections.defaultdict(list), collections.defaultdict(list)
    session = None
    for l in lines(os.path.join(args.work, "requests.txt")):
        if l.startswith(b"session "):
            session = l
        elif l:
            cpp_req[session].append(l)
    session = None
    for l in got:
        if l.startswith(b"session "):
            session = l
        elif l.startswith(b"id.begin "):
            url = l.split(b" ")[1]
            rust_req[session].append(b"" if url == b"-" else bytes.fromhex(url.decode()))
    if cpp_req != rust_req:
        for s in sorted(set(cpp_req) | set(rust_req)):
            if cpp_req[s] != rust_req[s]:
                print(f"REQUESTS DIFFER in {s.decode()}:\n  C++  {cpp_req[s][:5]}\n  Rust {rust_req[s][:5]}")
                break
        print("SERVICES PARITY: the requests differ")
        return 1
    total = sum(len(v) for v in cpp_req.values())
    mojang = sum(1 for v in cpp_req.values() for u in v if b"sessionserver" in u)
    print(f"{len(want) - 1} results identical; {total} requests identical in order and bytes "
          f"(Mojang {mojang}, Bordic {total - mojang}) over {len(cpp_req)} sessions")
    print("SERVICES PARITY: the native Rust services equal the C++ services on every event and every request")
    return 0


if __name__ == "__main__":
    sys.exit(main())
