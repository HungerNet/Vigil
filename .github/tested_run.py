"""Finds the run of Validate that has already built and tested this source, for release.yml (docs/RELEASE_PROCESS.md, section 1).

    python .github/tested_run.py [--github-output FILE]

It looks at HEAD and the commits behind it, newest first. A run counts when
  - its commit differs from HEAD in nothing but what is in no file of a release and in no test: .github and two documents for maintainers,
  - somebody pushed that commit to this repository (a pull request's run tests a merge, and may be a stranger's),
  - its "Validation complete" succeeded, so every required check did, and
  - the files that a release takes from it are still there (GitHub keeps them for 14 days).
Writes run_id and commit to FILE, both empty when there is none: then the release runs Validate itself.

Needs the whole history, git and gh (GH_TOKEN, GITHUB_REPOSITORY). Standard library only. Exit code 0 with and without a run.
"""

from __future__ import annotations

import argparse
import json
import os
import subprocess

NOT_IN_A_RELEASE = [":!.github", ":!docs/RELEASE_PROCESS.md", ":!docs/VALIDATION.md"]
FILES = {"vigil-validated", "vigil-mod", "vigil-inject"}
LOOK_AT = 50


def git(*args: str) -> str:
    return subprocess.run(["git", *args], check=True, capture_output=True, text=True).stdout


def ask(path: str) -> dict:
    out = subprocess.run(["gh", "api", f"repos/{os.environ['GITHUB_REPOSITORY']}/actions/{path}"], check=True, capture_output=True, text=True)
    return json.loads(out.stdout)


def same_source(commit: str) -> bool:
    return not git("diff", "--name-only", commit, "HEAD", "--", ".", *NOT_IN_A_RELEASE).strip()


def why_not(run: dict) -> str:
    """Empty: its files may be published."""
    jobs = ask(f"runs/{run['id']}/jobs?per_page=100")["jobs"]
    if [j["conclusion"] for j in jobs if j["name"] == "Validation complete"] != ["success"]:
        return "not every required check has succeeded"
    there = {a["name"] for a in ask(f"runs/{run['id']}/artifacts?per_page=100")["artifacts"] if not a["expired"]}
    return f"it has no {', '.join(sorted(FILES - there))} any more" if FILES - there else ""


def find() -> tuple[str, str]:
    for commit in git("rev-list", f"--max-count={LOOK_AT}", "HEAD").split():
        if not same_source(commit):
            continue
        for run in ask(f"workflows/validate.yml/runs?head_sha={commit}&event=push")["workflow_runs"]:
            no = why_not(run)
            print(f"{commit[:10]}, run {run['id']}: {no or 'tested, its files are published'}")
            if not no:
                return str(run["id"]), commit
    print("No run has tested this source: Validate runs now.")
    return "", ""


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--github-output")
    args = ap.parse_args()
    run, commit = find()
    if args.github_output:
        with open(args.github_output, "a", encoding="utf-8") as f:
            f.write(f"run_id={run}\ncommit={commit}\n")


if __name__ == "__main__":
    main()
