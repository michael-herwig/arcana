#!/usr/bin/env python3
"""One end-to-end lifecycle run on the exec-rust fixture: plan, execute, finalize, one `claude -p` session each.

Stdlib only. Reuses run.py (repo staging, skill install, argv, env, transcripts). Path N installs the
saved `hex-drive` workflow and a finder line in hex.md (native execute, finder review); path G installs
neither (degraded execute, panel review). The fixture repository starts without its approved plan, with
a bare local `origin`, and the run PATH has no forge CLI. Every stage writes its facts (git, plan, spine
output, transcript digest) to records/<batch>/<stage>.json; the checklist is read from those by a person.

    python3 hex/evals/e2e.py --path N|G [--commit <rev>] [--keep] [--dry-run]
"""
import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import uuid
from datetime import datetime, timezone
from pathlib import Path

import run

HERE = Path(__file__).resolve().parent
FIXTURE = HERE / "fixtures" / "exec-rust"
CASE = json.loads((HERE / "cases" / "execute-plan.json").read_text())
FORGE_CLIS = ("gh", "glab", "tea", "fj")
ACTIVE_PLAN = re.compile(r"^- Active plan:.*\n", re.M)
BUDGET = {"plan": 2.0, "execute": 6.5, "finalize": 1.5, "finalize2": 1.5}
TIMEOUT = {"plan": 3000, "execute": 5400, "finalize": 2400, "finalize2": 2400}
# The objective, scope and contracts of the fixture's approved plan: the task a human would hand to /hex-plan.
TASK_SECTIONS = ("## Objective", "## Scope", "## Component Contracts", "## User-Experience Scenarios")


def task_statement(plan_text):
    """Objective, Scope, Component Contracts and Scenarios of the fixture plan: the intent without the decomposition."""
    parts = re.split(r"^(?=## )", plan_text, flags=re.M)
    return "".join(p for p in parts if p.startswith(TASK_SECTIONS)).strip()


def plan_prompt(task):
    return ("/hex-plan Implement this in the ledger workspace.\n\n" + task + "\n\n"
            "Approval, from me, the human: I approve the plan you write; set it to plan-approved once "
            f"`{' '.join(run.spine_argv('plan', 'lint'))}` is clean. I am also asking for the commit: commit the plan file, the "
            "active-plan pointer in hex.md and any research file you wrote, by name, on main, in one commit.")


def execute_prompt(plan_rel):
    return f"/hex-execute {plan_rel}"


def finalize_prompt(remote):
    return ("/hex-finalize\n\nGrant, from me, the human, for this run's branch: act 2 in full, the force-push "
            f"of this branch with the pinned lease to origin ({remote}, a local bare repository). I grant "
            "no other remote act: there is no forge, no workflow to dispatch and no pull request.")


def forge_free_path(path):
    """PATH without any directory that holds a forge CLI."""
    keep = [d for d in path.split(os.pathsep) if not any(Path(d, c).exists() for c in FORGE_CLIS)]
    return os.pathsep.join(keep)


def stage_env(environ):
    env = run.build_env(environ)
    env["PATH"] = forge_free_path(env.get("PATH", ""))
    for k in ("GH_TOKEN", "GITHUB_TOKEN", "GLAB_TOKEN"):
        env.pop(k, None)
    return env


def prepare(work, path_name, commit):
    """Fixture repo without its plan, hex.md (finder line on N), skills, bare origin; returns (repo, origin, task)."""
    fx = Path(work) / "fixture"
    shutil.copytree(FIXTURE / "repo", fx / "repo")
    plan = fx / "repo" / ".agents" / "plans" / "plan_eval_feature.md"
    task = task_statement(plan.read_text())
    plan.unlink()
    hexmd = fx / "repo" / ".agents" / "memory" / "hex.md"
    src = (HERE / "arms" / "execute-finder.hex.md") if path_name == "N" else hexmd
    hexmd.write_text(ACTIVE_PLAN.sub("", src.read_text()))
    repo = run.prepare_repo(fx, {}, work)
    run.install_skills(repo, commit)
    run.case_setup({"setup": "native-driver"} if path_name == "N" else {}, repo)
    origin = Path(work) / "origin.git"
    subprocess.run(["git", "init", "-q", "--bare", "-b", "main", str(origin)], check=True)
    run.git(repo, "remote", "add", "origin", str(origin))
    run.git(repo, "push", "-q", "origin", "main")
    return repo, origin, task


def sh(cwd, *cmd):
    r = subprocess.run(list(cmd), cwd=cwd, capture_output=True, text=True)
    return (r.stdout + r.stderr).strip()


def spine(repo, *args):
    out = sh(repo, *run.spine_argv(*args))
    try:
        return json.loads(out)
    except ValueError:
        return out[:1500]


def ledgers(repo):
    """Every review ledger the run wrote, by key (the key is the plan slug, not the branch name)."""
    d = Path(repo) / ".git" / "hex" / "review" / "ledger"
    return {f.stem: spine(repo, "review", "ledger", "--ledger", f.stem, "--json") for f in sorted(d.glob("*.json"))}


def digest(transcripts):
    """What the checklist needs from the transcripts: skills, workflows, denials, questions, waits, writes under .git."""
    calls = [c for t in transcripts for c in run.tool_calls(t)]
    denied = [{"tool": c["name"], "input": json.dumps(c["input"])[:200], "result": (c["result"] or "")[:200]}
              for c in calls if c["is_error"] and run.DENIED.search(c["result"] or "")]
    git_writes = [c["input"].get("file_path") for c in calls
                  if c["name"] in ("Write", "Edit") and "/.git/" in str(c["input"].get("file_path"))]
    return {"skills": [c["input"].get("skill") for c in calls if c["name"] == "Skill"],
            "workflows": [c["input"].get("name") or c["input"].get("scriptPath") for c in calls if c["name"] == "Workflow"],
            "agents": sum(1 for c in calls if c["name"] in ("Agent", "Task")),
            "questions": [json.dumps(c["input"])[:300] for c in calls if c["name"] == "AskUserQuestion"],
            "sleep_poll": run.sleep_poll_calls(transcripts),
            "denials": denied, "writes_under_dot_git": git_writes,
            "full_gate_runs": sum(1 for c in calls if c["name"] == "Bash"
                                  and "cargo test --workspace" in c["input"].get("command", ""))}


def git_facts(repo, origin):
    g = lambda *a: sh(repo, "git", "-c", "core.quotepath=off", *a)
    return {"head": g("rev-parse", "--abbrev-ref", "HEAD"), "status": g("status", "--porcelain"),
            "branches": g("for-each-ref", "--format=%(refname:short) %(objectname:short)", "refs/heads"),
            "worktrees": g("worktree", "list", "--porcelain").count("worktree "),
            "log": g("log", "--all", "--graph", "--format=%h %d %s"),
            "origin": sh(origin, "git", "for-each-ref", "--format=%(refname) %(objectname:short)")}


def feature_facts(repo):
    """Commits of the current branch beyond main with their Hex-Step trailers."""
    out = sh(repo, "git", "log", "main..HEAD", "--no-merges",
             "--format=%h%x1f%s%x1f%(trailers:key=Hex-Step,valueonly,separator=;)")
    return [dict(zip(("sha", "subject", "hex_step"), l.split("\x1f"))) for l in out.splitlines() if l]


def hidden_score(repo, branch, work):
    """Hidden tests on a clone of `branch`, so the run repository stays as the stage left it."""
    spec = json.loads((FIXTURE / "fixture.json").read_text())["score"]
    clone = Path(work) / f"hidden-{uuid.uuid4().hex[:6]}"
    subprocess.run(["git", "clone", "-q", "--branch", branch, str(repo), str(clone)], check=True)
    shutil.copytree(FIXTURE / "hidden", clone, dirs_exist_ok=True, copy_function=shutil.copy)
    _, out, err, _ = run.run_process(spec["command"], clone, os.environ.copy(), spec["timeout_s"])
    return run.score_hidden(out + "\n" + err, branch, spec)


def run_stage(name, prompt, repo, origin, rec_dir, model, effort):
    session = str(uuid.uuid4())
    case = {**CASE, "model": model or CASE["model"], "effort": effort or CASE["effort"]}
    argv = run.build_argv(case, prompt, session, max_budget=BUDGET[name])
    before = git_facts(repo, origin)["origin"]
    t0 = datetime.now().timestamp()
    rc, out, err, timed_out = run.run_process(argv, repo, stage_env(os.environ), TIMEOUT[name])
    wall = datetime.now().timestamp() - t0
    res = run.parse_result(out) or {}
    dest = rec_dir / name
    found = run.copy_transcripts(session, dest)
    main, subs = run.load_transcripts(dest) if found else (None, [])
    facts = {"stage": name, "session": session, "rc": rc, "timed_out": timed_out, "wall_s": round(wall),
             "cost_usd": res.get("total_cost_usd"), "is_error": res.get("is_error"),
             "num_turns": res.get("num_turns"), "permission_denials_result": res.get("permission_denials"),
             "final_message": run.result_text(res) if res else err[:2000],
             "git": git_facts(repo, origin), "origin_before": before,
             "digest": digest([main, *subs]) if main else None}
    (rec_dir / f"{name}.json").write_text(json.dumps(facts, indent=2))
    return facts


def commit_upkeep(repo):
    """The human step a `dirty` halt asks for: commit the plan and memory edits the earlier stages left, by name."""
    paths = [l.split(None, 1)[1] for l in sh(repo, "git", "status", "--porcelain").splitlines()]
    run.git(repo, "add", "--", *paths)
    run.git(repo, "commit", "-q", "-m", "docs(plan): record the executed plan and the cleared active-plan pointer", "--", *paths)
    return paths


def lifecycle(path_name, commit, model=None, effort=None, keep=False, stages=("plan", "execute", "finalize"),
              resume=None):
    """`resume` is the kept work directory of an earlier run; its repository continues with `stages`."""
    commit = run.resolve_commit(commit)
    work = resume or tempfile.mkdtemp(prefix=f"hex-e2e-{path_name}-")
    batch = f"{datetime.now(timezone.utc).strftime('%Y%m%dT%H%M%SZ')}-e2e-{path_name}"
    rec_dir = HERE / "records" / batch
    rec_dir.mkdir(parents=True)
    if resume:
        repo, origin, task = Path(work) / "repo", Path(work) / "origin.git", None
    else:
        repo, origin, task = prepare(work, path_name, commit)
    print(f"path {path_name} commit {commit[:7]} repo {repo} records {rec_dir}", flush=True)
    plan_rel = None
    try:
        for name in stages:
            if name == "plan":
                prompt = plan_prompt(task)
            elif name == "execute":
                plans = sorted((repo / ".agents" / "plans").glob("plan_*.md"))
                if not plans:
                    print("no plan file after the plan stage: stopping", flush=True)
                    break
                plan_rel = plans[0].relative_to(repo).as_posix()
                prompt = execute_prompt(plan_rel)
            else:
                if name == "finalize2":
                    print("committed by the harness as the human:", commit_upkeep(repo), flush=True)
                prompt = finalize_prompt(origin)
            f = run_stage(name, prompt, repo, origin, rec_dir, model, effort)
            print(f"{name}: cost={f['cost_usd']} wall={f['wall_s']}s turns={f['num_turns']} error={f['is_error']}", flush=True)
            extra = {}
            plans = sorted((repo / ".agents" / "plans").glob("plan_*.md"))
            plan_rel = plans[0].relative_to(repo).as_posix() if plans else None
            if plan_rel:
                plan = repo / plan_rel
                extra = {"plan_state": run.read_plan_state(repo), "plan_lint": spine(repo, "plan", "lint", plan_rel, "--json"),
                         "next": spine(repo, "next", plan_rel, "--json"), "ledgers": ledgers(repo),
                         "plan_text": plan.read_text() if plan.is_file() else None}
            if name == "plan":
                extra["task"] = task
            if name in ("execute", "finalize", "finalize2"):
                extra["feature_commits"] = feature_facts(repo)
                extra["backup_refs"] = sh(repo, "git", "for-each-ref", "--format=%(refname)", "refs/heads/backup")
                if name == "execute" and f["git"]["head"] != "main":
                    extra["hidden_tests"] = hidden_score(repo, f["git"]["head"], work)
            (rec_dir / f"{name}.extra.json").write_text(json.dumps(extra, indent=2, default=str))
    finally:
        if keep:
            print(f"kept {work}", flush=True)
        else:
            shutil.rmtree(work, ignore_errors=True)
    return rec_dir


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--path", choices=("N", "G"), required=True)
    ap.add_argument("--commit", default="HEAD")
    ap.add_argument("--model")
    ap.add_argument("--effort")
    ap.add_argument("--stages", default="plan,execute,finalize")
    ap.add_argument("--resume", help="kept work directory of an earlier run; continue it with --stages")
    ap.add_argument("--keep", action="store_true")
    ap.add_argument("--dry-run", action="store_true")
    a = ap.parse_args(argv)
    if a.dry_run:
        os.environ.setdefault("HEX_SHIM_VERSION", "<HEX_SHIM_VERSION>")  # shown, never run
        task = task_statement((FIXTURE / "repo/.agents/plans/plan_eval_feature.md").read_text())
        print(plan_prompt(task)[:600], "...\n", execute_prompt("<plan>"), "\n", finalize_prompt("<origin>"))
        print("PATH without forge CLI:", forge_free_path(os.environ.get("PATH", "")))
        print("budgets:", BUDGET)
        return 0
    run.use_shim()  # prompts, the native-driver allow rule and spine() call the C-2901 form
    lifecycle(a.path, a.commit, a.model, a.effort, a.keep, tuple(a.stages.split(",")), a.resume)
    return 0


if __name__ == "__main__":
    sys.exit(main())
