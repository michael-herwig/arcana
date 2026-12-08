#!/usr/bin/env python3
"""Run the `claude plugin eval` cases (skill triggers, one short phase) against a pinned commit.

Spike 7: `claude plugin eval` loads a single skill directory as its target, but not a directory
of skills (a grim-installed `.claude/skills/` or the hex source tree): no plugin resolves and no
skill fires. A two-file wrapper does load the whole set: `.claude-plugin/plugin.json` beside a
`skills/` directory holding the installed skill directories. This script stages that wrapper in a
temp dir from the skill text at --commit, adds `plugin-eval/evals/`, runs the suite, writes the
result JSON under records/, and removes the temp dir.

Limit: `claude plugin eval` refuses a Bash grant when its sandbox backend (bubblewrap, socat) is
missing, and this script passes no tool allowance, so cases run with Read, Glob, Grep, Skill and
Task only. A refusal case ("did not write / push / commit") then passes trivially. `case_run.py`
is the runner the suite's refusal cases need: it runs the same case files headless with Bash
granted and grades the fixture (no_commit, tree_unchanged, remote_unchanged). Those grader types
are unknown to `claude plugin eval`; use this script only for the trigger cases.

Before launching, run.use_shim puts the test-only ocx shim first on PATH, builds the hex binary (or takes
HEX_SPINE_BIN) and sets HEX_SHIM_VERSION, so a case's `ocx package exec ocx.sh/arcana/hex:<V> -- hex ...` runs it.
"""
import argparse
import json
import shutil
import subprocess
import sys
import tempfile
from datetime import datetime, timezone
from pathlib import Path

import run

PLUGIN_JSON = {"name": "hex-evals", "version": "0.0.0",
               "description": "Eval wrapper around the hex skills of one commit"}


def stage(commit, dest):
    """Build the wrapper plugin at dest: plugin.json, skills/ at commit, evals/ from this tree."""
    dest = Path(dest)
    (dest / ".claude-plugin").mkdir(parents=True)
    (dest / ".claude-plugin" / "plugin.json").write_text(json.dumps(PLUGIN_JSON, indent=2) + "\n")
    tmp = Path(tempfile.mkdtemp(prefix="hex-eval-skills-"))
    try:
        (tmp / ".git" / "info").mkdir(parents=True)  # install_skills writes an exclude line
        run.install_skills(tmp, commit)
        shutil.copytree(tmp / ".claude" / "skills", dest / "skills")
    finally:
        shutil.rmtree(tmp, ignore_errors=True)
    shutil.copytree(run.HERE / "plugin-eval" / "evals", dest / "evals")
    # The short-phase case seeds its workspace from this copy (see its scaffold.sh).
    shutil.copytree(run.HERE / "fixtures" / "exec-rust" / "repo", dest / "evals" / "execute-dry-run" / "repo")
    return dest


def build_argv(target, out_json, a):
    argv = ["claude", "plugin", "eval", str(target), "--trust-plugin", "--no-publish",
            "--json", str(out_json), "--scaffold", "--max-cost-usd", str(a.max_cost_usd), "--model", a.model]
    if a.runs:
        argv += ["--runs", str(a.runs)]
    if a.case:
        argv += ["--case", a.case]
    return argv


def main(argv=None):
    ap = argparse.ArgumentParser(
        description=__doc__.splitlines()[0] + "\n\nCannot grant Bash without the sandbox backend "
        "(bubblewrap, socat), so refusal cases pass vacuously here. Use case_run.py, the runner "
        "the suite's refusal cases need.",
        formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--commit", default=run.BASELINE_COMMIT)
    ap.add_argument("--model", default="sonnet")
    ap.add_argument("--runs", type=int, help="per-case runs (default: each case's own, else 3)")
    ap.add_argument("--case", help="case name glob")
    ap.add_argument("--max-cost-usd", type=float, default=3.0)
    ap.add_argument("--dry-run", action="store_true")
    a = ap.parse_args(argv)
    commit = run.resolve_commit(a.commit)
    records = run.HERE / "records"
    out = records / f"{datetime.now(timezone.utc).strftime('%Y%m%dT%H%M%SZ')}-plugin-eval-{commit[:7]}.json"
    work = Path(tempfile.mkdtemp(prefix="hex-plugin-eval-"))
    try:
        target = stage(commit, work / "hex-evals")
        argv_ = build_argv(target, out, a)
        if a.dry_run:
            print(json.dumps(argv_))
            print("skills:", ", ".join(sorted(p.name for p in (target / "skills").iterdir())))
            return 0
        records.mkdir(exist_ok=True)
        run.use_shim()  # the cases' spine calls resolve to the source-built binary
        rc = subprocess.run(argv_, cwd=work, env=run.build_env(run.os.environ)).returncode
        print(f"result: {out} (commit {commit}, exit {rc})")
        return rc
    finally:
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())
