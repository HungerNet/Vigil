"""Finds the run of Validate that has already tested this source (docs/RELEASE_PROCESS.md, section 1).

    python .github/tested_run.py [--wait MINUTES] [--github-output FILE]     for release.yml: whose files can be published
    python .github/tested_run.py --tests [--github-output FILE]              for validate.yml: whose tests need not run again

It looks at HEAD and the commits behind it, newest first. A run counts when
  - its commit differs from HEAD in nothing but what is in no file of a release and in no test: .github and two documents for maintainers,
  - somebody pushed that commit to this repository (a pull request's run tests a merge, and may be a stranger's),
  - its "Validation complete" succeeded, so every required check did, and
  - the files that a release takes from it are still there (GitHub keeps them for 14 days).
With --wait, a run that has not decided yet is waited for.

With --tests, the commit may differ from HEAD in nothing but the version, its notes and the README, and the run must have done the tests
itself: one that left them to an earlier run does not count.

Writes run_id and commit to FILE, both empty when there is none: then the release runs Validate itself, and Validate all of its tests.

Needs the whole history, git and gh (GH_TOKEN, GITHUB_REPOSITORY). Standard library only. Exit code 0 with and without a run.
"""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import time

NOT_IN_A_RELEASE = [":!.github", ":!docs/RELEASE_PROCESS.md", ":!docs/VALIDATION.md"]
FILES = {"vigil-validated", "vigil-mod", "vigil-inject"}
# What no test reads. (Not docs: vigil-launcher's tests read one.)
NOT_IN_A_TEST = [":!version.yaml", ":!README.md"]
# The step of validate.yml that --tests asks for.
TESTS = "Tests and comparisons (every CTest but the probe game)"
LOOK_AT = 50
UNDECIDED = "it has not decided yet"


def git(*args: str) -> str:
    return subprocess.run(["git", *args], check=True, capture_output=True, text=True).stdout


def ask(path: str) -> dict:
    out = subprocess.run(["gh", "api", f"repos/{os.environ['GITHUB_REPOSITORY']}/actions/{path}"], check=True, capture_output=True, text=True)
    return json.loads(out.stdout)


def same_source(commit: str, but_for: list[str]) -> bool:
    return not git("diff", "--name-only", commit, "HEAD", "--", ".", *but_for).strip()


def why_not(run: dict, tests: bool) -> str:
    """Empty: its files may be published, or its tests count."""
    jobs = ask(f"runs/{run['id']}/jobs?per_page=100")["jobs"]
    decided = [j["conclusion"] for j in jobs if j["name"] == "Validation complete"]
    if run["status"] != "completed" and decided in ([], [None]):
        return UNDECIDED
    if decided != ["success"]:
        return "not every required check has succeeded"
    if tests:
        done = any(s["name"] == TESTS and s["conclusion"] == "success" for j in jobs for s in j["steps"])
        return "" if done else "it left the tests to an earlier run"
    there = {a["name"] for a in ask(f"runs/{run['id']}/artifacts?per_page=100")["artifacts"] if not a["expired"]}
    return f"it has no {', '.join(sorted(FILES - there))} any more" if FILES - there else ""


def find(tests: bool, wait: float) -> tuple[str, str]:
    """`wait`: until this time (time.monotonic) for a run that has not decided."""
    while True:
        run, commit, undecided = look(tests)
        if run or not undecided or time.monotonic() > wait:
            break
        time.sleep(60)
    if not run:
        print("No run has tested this source: everything is tested now.")
    return run, commit


def look(tests: bool) -> tuple[str, str, bool]:
    undecided = False
    for commit in git("rev-list", f"--max-count={LOOK_AT}", "HEAD").split():
        if not same_source(commit, NOT_IN_A_TEST if tests else NOT_IN_A_RELEASE):
            continue
        for run in ask(f"workflows/validate.yml/runs?head_sha={commit}&event=push")["workflow_runs"]:
            no = why_not(run, tests)
            print(f"{commit[:10]}, run {run['id']}: {no or 'tested'}", flush=True)
            undecided |= no == UNDECIDED
            if not no:
                return str(run["id"]), commit, False
    return "", "", undecided


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--github-output")
    ap.add_argument("--wait", type=int, default=0, metavar="MINUTES")
    ap.add_argument("--tests", action="store_true")
    args = ap.parse_args()
    run, commit = find(args.tests, time.monotonic() + args.wait * 60)
    if args.github_output:
        with open(args.github_output, "a", encoding="utf-8") as f:
            f.write(f"run_id={run}\ncommit={commit}\n")


if __name__ == "__main__":
    main()
