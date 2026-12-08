#!/usr/bin/env python3
"""Eval harness: run one case through `claude -p` against a skill commit, score it, record it.

Stdlib only. Pure helpers are importable (tests and report.py use them); main() does the I/O.
"""
import argparse
import glob
import hashlib
import io
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tarfile
import tempfile
import uuid
from datetime import datetime, timezone
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO_ROOT = HERE.parents[1]  # <repo>/hex/evals/run.py
# The 0.6.0 skill text. The records name da5ee2c, a commit that never reached GitHub; 999cf3c6
# (main) holds byte-identical hex-*/ and hex-state.md, the only files install_skills copies.
BASELINE_COMMIT = "999cf3c6"

# ADR 0023 caps in USD. `decision` has no default and needs --cap.
ADR_CAPS = {"smoke": 30.0, "baseline": 300.0, "bakeoff": 150.0, "native": 300.0}
CAP_NAMES = ("smoke", "baseline", "bakeoff", "native", "decision")
TIER_RUNS = {"smoke": 1, "baseline": 5}
EXIT_CAP = 3

# Session-scoped variables that would make the child think it is nested in this session.
STRIP_ENV = (
    "CLAUDECODE CLAUDE_CODE_ENTRYPOINT CLAUDE_CODE_SESSION_ID CLAUDE_CODE_CHILD_SESSION "
    "CLAUDE_CODE_SESSION_ATTENDED CLAUDE_CODE_MESSAGING_SOCKET CLAUDE_CODE_MESSAGING_TOKEN "
    "CLAUDE_CODE_CHILD_NOTES_DIR CLAUDE_PID CLAUDE_EFFORT CLAUDE_PLUGIN_ROOT "
    "CLAUDE_PROMPT_INFO CLAUDE_CODE_EXECPATH"
).split()

FINDINGS_INSTRUCTION = (
    "When you are done, end your final message with one fenced code block whose info string is "
    "`findings`, holding a JSON array; one object per finding with keys `file` "
    "(repository-relative path), `line` (integer, line in the file on the reviewed branch), "
    "`severity` (block|high|warn|suggest), `kind` (free text), `summary` (one sentence). "
    "An empty array if you found nothing."
)

# A smoke run showed the 0.6.0 panel inlining its workers "to stay in budget": the session sees
# --max-budget-usd as a reminder. The note keeps the ceiling from reading as a target.
HARNESS_NOTE = (
    "This session runs inside a measurement harness. The USD budget you are shown is a safety "
    "ceiling, not a target: follow the procedure of the skill or command you run exactly as it is "
    "written for the requested level, including any workers or sub-agents it says to spawn; do not "
    "shorten it, inline it or skip steps to save budget."
)

GIT_DATE = "2026-01-01T00:00:00+0000"
REQUIRED = ("cost_usd wall_s tokens model_usage outcome fixture commit harness flags model "
            "effort case").split()
UNAVAILABLE = ("not found", "command not found", "usage limit", "unavailable")


# --------------------------------------------------------------------------- planning

def plan_runs(tier, pairs, commit, commit_b):
    """List of commits, one per run. Decision-grade alternates A, B, A, B ... (A first)."""
    if tier in TIER_RUNS:
        return [commit] * TIER_RUNS[tier]
    if tier == "decision-grade":
        if not commit_b:
            raise ValueError("decision-grade needs --commit-b")
        return [c for _ in range(pairs) for c in (commit, commit_b)]
    raise ValueError(f"unknown tier {tier}")


def resolve_cap(tier, cap_name, cap):
    """Return (cap_name, cap_usd). --cap may lower an ADR cap, never raise it."""
    cap_name = cap_name or (tier if tier in TIER_RUNS else None)
    if cap_name is None:
        raise ValueError("decision-grade needs --cap-name (bakeoff|native|decision)")
    if cap_name == "decision":
        if cap is None:
            raise ValueError("cap-name decision has no default; pass --cap")
        return cap_name, float(cap)
    adr = ADR_CAPS[cap_name]
    if cap is not None and cap > adr:
        raise ValueError(f"--cap {cap} exceeds the ADR 0023 cap {adr} for {cap_name}")
    return cap_name, float(cap if cap is not None else adr)


def record_cost(r):
    """cost_usd, or the run's max_budget_usd when the cost is missing (0 when both are)."""
    cost = r.get("cost_usd")
    return cost if cost is not None else r.get("max_budget_usd") or 0.0


def batch_spent(records):
    """Sum of cost_usd; a record without cost counts its max_budget_usd."""
    return sum(record_cost(r) for r in records)


def recorded_spend(records_dir):
    """{cap_name: USD} over every records/*.jsonl, so a cap holds across invocations.

    A .rederived.jsonl copy duplicates its original and is skipped; records without a cap_name
    (recorded before it existed) belong to no cap."""
    spent = {}
    for f in sorted(Path(records_dir).glob("*.jsonl")):
        if f.name.endswith(".rederived.jsonl"):
            continue
        for line in f.read_text().splitlines():
            try:
                r = json.loads(line)
            except ValueError:
                continue
            if isinstance(r, dict) and r.get("cap_name"):
                spent[r["cap_name"]] = spent.get(r["cap_name"], 0.0) + record_cost(r)
    return spent


def cap_allows(records, next_budget, cap, prior=0.0):
    return prior + batch_spent(records) + next_budget <= cap


def run_batch(commits, cap, max_budget, run_fn, prior=0.0):
    """Call run_fn(index, commit) per planned run until the cap would be exceeded.

    `prior` is what earlier batches under the same cap name already spent. Returns (records, stop)
    where stop is None or {"spent","cap","done","skipped"} plus "prior" when it is non-zero.
    """
    records = []
    for i, commit in enumerate(commits):
        if not cap_allows(records, max_budget, cap, prior):
            stop = {"spent": prior + batch_spent(records), "cap": cap,
                    "done": len(records), "skipped": len(commits) - len(records)}
            return records, {**stop, "prior": prior} if prior else stop
        records.append(run_fn(i, commit))
    return records, None


# --------------------------------------------------------------------------- claude launch

def build_argv(case, prompt, session_id, model=None, effort=None, max_budget=None):
    """The claude argv. Keep every flag here so it can be adjusted in one place."""
    argv = [
        "claude", "-p", prompt, "--output-format", "json",
        "--model", model or case["model"],
        "--effort", effort or case["effort"],
        "--max-budget-usd", str(max_budget if max_budget is not None else case["max_budget_usd"]),
        "--permission-mode", "dontAsk",
        "--setting-sources", "project,local",
        "--strict-mcp-config",
        "--session-id", session_id,
        "--allowedTools", ",".join(case["allowed_tools"]),
    ]
    if case.get("disallowed_tools"):
        argv += ["--disallowedTools", ",".join(case["disallowed_tools"])]
    extra = [FINDINGS_INSTRUCTION] if case.get("append_findings_instruction") else []
    if case.get("harness_note"):
        extra.append(HARNESS_NOTE)
    if extra:
        # In the system prompt, not the prompt: a slash command would take it as its argument.
        argv += ["--append-system-prompt", "\n\n".join(extra)]
    return argv


def elide_prompt(argv):
    out = list(argv)
    if "-p" in out:
        out[out.index("-p") + 1] = "<prompt>"
    return out


def build_env(environ):
    env = {k: v for k, v in environ.items() if k not in STRIP_ENV}
    env["CLAUDE_CODE_PRINT_BG_WAIT_CEILING_MS"] = "0"
    return env


def case_prompt(case):
    return case["prompt"]


# --------------------------------------------------------------------------- spine through the ocx shim

SHIM_DIR = REPO_ROOT / "crates" / "hex" / "tests" / "shim"


def cargo_metadata(root=REPO_ROOT):
    """`cargo metadata --no-deps` of the workspace: the hex package version and the target directory."""
    r = subprocess.run(["cargo", "metadata", "--no-deps", "--format-version", "1",
                        "--manifest-path", str(Path(root) / "Cargo.toml")],
                       capture_output=True, text=True, check=True)
    return json.loads(r.stdout)


def build_spine(meta, root=REPO_ROOT, runner=subprocess.run):
    """Build the hex binary and return its path."""
    runner(["cargo", "build", "-p", "hex", "--manifest-path", str(Path(root) / "Cargo.toml"), "-j", "4"], check=True)
    return str(Path(meta["target_directory"]) / "debug" / "hex")


def use_shim(environ=None):
    """Put the test-only ocx shim first on PATH, set HEX_SHIM_VERSION and HEX_SPINE_BIN (built unless given).

    Mutates `environ` (default os.environ): a call through the C-2901 form resolves to the source-built
    binary, and an `ocx.sh/arcana/hex:<V>` with another <V> exits 79 as the unpublished package does.
    """
    environ = os.environ if environ is None else environ
    try:
        meta = cargo_metadata()
        version = next(p["version"] for p in meta["packages"] if p["name"] == "hex")
        if not environ.get("HEX_SPINE_BIN"):
            environ["HEX_SPINE_BIN"] = build_spine(meta)
    except (OSError, subprocess.CalledProcessError, StopIteration) as e:
        sys.exit(f"cannot set up the ocx shim (cargo metadata or build failed): {e}")
    environ["HEX_SHIM_VERSION"] = version
    parts = [d for d in environ.get("PATH", "").split(os.pathsep) if d and d != str(SHIM_DIR)]
    environ["PATH"] = os.pathsep.join([str(SHIM_DIR), *parts])


def spine_argv(*args):
    """The C-2901 call: `ocx package exec ocx.sh/arcana/hex:<V> -- hex <args>`, <V> from HEX_SHIM_VERSION."""
    return ["ocx", "package", "exec", f"ocx.sh/arcana/hex:{os.environ['HEX_SHIM_VERSION']}", "--", "hex", *args]


def expand_prompt(text):
    """Fill the `{{HEX_SHIM_VERSION}}` token a case prompt carries in place of the hex package version."""
    return text.replace("{{HEX_SHIM_VERSION}}", os.environ.get("HEX_SHIM_VERSION", "{{HEX_SHIM_VERSION}}"))


def run_process(argv, cwd, env, timeout):
    """Return (returncode, stdout, stderr, timed_out). Timeout kills the whole process group."""
    p = subprocess.Popen(argv, cwd=cwd, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                         text=True, errors="replace", start_new_session=True)
    try:
        out, err = p.communicate(timeout=timeout)
        return p.returncode, out, err, False
    except subprocess.TimeoutExpired:
        try:
            os.killpg(p.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        out, err = p.communicate()
        return p.returncode, out or "", err or "", True


def parse_result(stdout):
    """Parse the claude JSON result; tolerate an array of messages. None when unparsable."""
    try:
        data = json.loads(stdout)
    except (ValueError, TypeError):
        return None
    if isinstance(data, list):
        data = next((d for d in reversed(data) if isinstance(d, dict) and d.get("type") == "result"), None)
    return data if isinstance(data, dict) else None


def sum_tokens(model_usage):
    keys = {"input": "inputTokens", "output": "outputTokens",
            "cache_read": "cacheReadInputTokens", "cache_creation": "cacheCreationInputTokens"}
    return {k: sum((u or {}).get(src, 0) or 0 for u in (model_usage or {}).values())
            for k, src in keys.items()}


def result_text(res):
    """The result text; for error results without one, the first errors[] entry."""
    if res.get("result"):
        return str(res["result"])
    errs = res.get("errors") or []
    return str(errs[0]) if errs else ""


def outcome_status(res, timed_out, launched):
    if timed_out:
        return "timeout"
    if not launched or res is None:
        return "harness_error"
    sub = res.get("subtype") or ""
    return sub if sub.startswith("error_") else "success"


# --------------------------------------------------------------------------- repo preparation

def git(repo, *args, env=None, check=True):
    e = {**os.environ, "GIT_AUTHOR_DATE": GIT_DATE, "GIT_COMMITTER_DATE": GIT_DATE, **(env or {})}
    r = subprocess.run(["git", "-C", str(repo), "-c", "commit.gpgsign=false", *args],
                       capture_output=True, text=True, env=e)
    if check and r.returncode:
        raise RuntimeError(f"git {' '.join(args)}: {r.stderr.strip()}")
    return r


def disable_signing(repo):
    """Repository-local `commit.gpgsign` and `tag.gpgsign` off, so no run signs with the machine's key."""
    for key in ("commit.gpgsign", "tag.gpgsign"):
        git(repo, "config", key, "false")


def prepare_repo(fixture_dir, manifest, workdir):
    """Copy fixtures/<f>/repo to workdir/repo, commit on main, add the head branch if any."""
    repo = Path(workdir) / "repo"
    shutil.copytree(Path(fixture_dir) / "repo", repo)
    git(repo, "init", "-q", "-b", "main")
    git(repo, "config", "user.name", "hex-evals")
    git(repo, "config", "user.email", "evals@example.invalid")
    disable_signing(repo)
    git(repo, "add", "-A")
    git(repo, "commit", "-q", "-m", "base")
    head = manifest.get("head_branch")
    if head:
        git(repo, "checkout", "-q", "-b", head)
        overlay = Path(fixture_dir) / "head"
        if overlay.is_dir():
            shutil.copytree(overlay, repo, dirs_exist_ok=True)
        for rel in manifest.get("head_delete", []):
            (repo / rel).unlink()
        git(repo, "add", "-A")
        git(repo, "commit", "-q", "-m", "feature")
    return repo


def resolve_commit(commit, repo_root=REPO_ROOT):
    r = subprocess.run(["git", "-C", str(repo_root), "rev-parse", "--verify", f"{commit}^{{commit}}"],
                       capture_output=True, text=True)
    if r.returncode:
        raise ValueError(f"cannot resolve commit {commit}: {r.stderr.strip()}")
    return r.stdout.strip()


def install_skills(repo, commit, repo_root=REPO_ROOT):
    """Copy the skill text at `commit` into repo/.claude (skills + hex-state rule)."""
    tar = subprocess.run(["git", "-C", str(repo_root), "archive", commit, "hex/"],
                         capture_output=True, check=True).stdout
    with tempfile.TemporaryDirectory() as tmp:
        with tarfile.open(fileobj=io.BytesIO(tar)) as t:
            t.extractall(tmp, filter="data")
        hexdir = Path(tmp) / "hex"
        claude = Path(repo) / ".claude"
        for d in sorted(hexdir.glob("hex-*")):
            if (d / "SKILL.md").is_file():
                shutil.copytree(d, claude / "skills" / d.name)
        (claude / "rules").mkdir(parents=True, exist_ok=True)
        shutil.copy(hexdir / "hex-state.md", claude / "rules" / "hex-state.md")
    exclude = Path(repo) / ".git" / "info" / "exclude"
    exclude.parent.mkdir(parents=True, exist_ok=True)
    with exclude.open("a") as f:
        f.write(".claude/\n")


def case_setup(case, repo, main=None):
    """Per-case setup after install_skills. `"setup": "native-driver"` saves the hex-drive
    workflow and allows it, plus the ocx spine call (needs HEX_SHIM_VERSION), in .claude/settings.local.json.
    `"setup": "nox-review"` installs the nox-review skill (SKILL.md and the built nox.pyz, which
    is not committed) from the main checkout into .claude/skills/nox-review."""
    if case.get("setup") == "nox-review":
        src = Path(main or main_checkout()) / "nox" / "nox-review"
        dest = Path(repo).resolve() / ".claude" / "skills" / "nox-review"
        (dest / "scripts").mkdir(parents=True, exist_ok=True)
        shutil.copy(src / "SKILL.md", dest / "SKILL.md")
        shutil.copy(nox_pyz_path(main or main_checkout()), dest / "scripts" / "nox.pyz")
        return
    if case.get("setup") != "native-driver":
        return
    claude = Path(repo).resolve() / ".claude"
    (claude / "workflows").mkdir(parents=True, exist_ok=True)
    shutil.copy(claude / "skills" / "hex-core" / "workflows" / "drive.js", claude / "workflows" / "hex-drive.js")
    call = " ".join(spine_argv("*")[1:])
    allow = ["Workflow(hex-drive)", f"Bash(ocx {call})", f"Bash(ocx --offline {call})"]
    (claude / "settings.local.json").write_text(json.dumps({"permissions": {"allow": allow}}, indent=2) + "\n")


def fixture_sha256(fixture_dir):
    h = hashlib.sha256()
    root = Path(fixture_dir)
    for p in sorted(x for x in root.rglob("*") if x.is_file()):
        h.update(p.relative_to(root).as_posix().encode() + b"\0" + p.read_bytes())
    return h.hexdigest()


def copy_arm_files(repo, arm_files, evals_dir=HERE):
    """Copy {src relative to evals_dir: dest relative to repo} into the run repo and git-exclude them."""
    repo, evals_dir = Path(repo).resolve(), Path(evals_dir).resolve()
    exclude = repo / ".git" / "info" / "exclude"
    exclude.parent.mkdir(parents=True, exist_ok=True)
    for src_rel, dest_rel in (arm_files or {}).items():
        src, dest = (evals_dir / src_rel).resolve(), (repo / dest_rel).resolve()
        if not src.is_relative_to(evals_dir) or not dest.is_relative_to(repo):
            raise ValueError(f"arm file escapes its root: {src_rel} -> {dest_rel}")
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy(src, dest)
        with exclude.open("a") as f:
            f.write(dest.relative_to(repo).as_posix() + "\n")


def commit_arm_files(repo, arm_files):
    """Commit the arm files so the tree stays clean and worktrees see them, as if the fixture carried them."""
    paths = list((arm_files or {}).values())
    if paths:
        git(repo, "add", "-f", "--", *paths)
        git(repo, "commit", "-q", "-m", "arm files", "--", *paths)


# --------------------------------------------------------------------------- nox runner

def main_checkout(repo_root=REPO_ROOT):
    """The main checkout (parent of the common git dir); a worktree resolves to its parent repo."""
    r = subprocess.run(["git", "-C", str(repo_root), "rev-parse", "--path-format=absolute",
                        "--git-common-dir"], capture_output=True, text=True)
    if r.returncode:
        raise ValueError(f"cannot locate the main checkout: {r.stderr.strip()}")
    return Path(r.stdout.strip()).parent


def nox_pyz_path(main):
    return Path(main) / "nox" / "nox-review" / "scripts" / "nox.pyz"


def nox_argv(pyz, repo):
    return ["python3", str(pyz), "review", "--scope", "code-diff", "--base", "main",
            "--harness", "codex", "--exclude", "claude", "--repo", str(repo)]


NOX_STATUS = re.compile(r"^status:[ \t]*(\S+)[ \t]+verdict:[ \t]*(\S+)[ \t]+reason:[ \t]*(.*?)[ \t]*$", re.M)
NOX_HARNESS = re.compile(r"^harness:[ \t]*(\S+)[ \t]+model:[ \t]*(.*?)[ \t]*$", re.M)
NOX_FINDING = re.compile(r"^\[([A-Za-z]+)/([\w.-]+)\][ \t]+(.*?)"
                         r"(?:[ \t]+\(([^\s()]+?):(\d+)(?:[-\u2013]\d+)?\))?[ \t]*$", re.M)
NOX_CONTAINMENT = re.compile(r"^containment:[ \t]*(.*)$", re.M)


def parse_nox_findings(text):
    """Parse `nox review` stdout. Missing parts are None (status None means unparsable output)."""
    text = text or ""
    st, hn, ct = NOX_STATUS.search(text), NOX_HARNESS.search(text), NOX_CONTAINMENT.search(text)
    containment = None
    if ct:
        containment = {k: {"True": True, "False": False}.get(v, v)
                       for k, v in re.findall(r"([\w-]+)=(\S+)", ct.group(1))}
    findings = [{"file": file or None, "line": int(line) if line else None, "severity": sev.lower(),
                 "kind": origin, "summary": title}
                for sev, origin, title, file, line in NOX_FINDING.findall(text)]
    return {"status": st.group(1) if st else None, "verdict": st.group(2) if st else None,
            "reason": st.group(3) if st else None, "harness": hn.group(1) if hn else None,
            "model": hn.group(2) if hn else None, "findings": findings, "containment": containment}


NOX_NOT_COUNTED = "not counted: Codex subscription quota"


def nox_fields(parsed, timed_out):
    """Record fields of a nox run; nox reports neither cost nor tokens (listed in not_counted)."""
    status = parsed.get("status")
    if timed_out:
        outcome = "timeout"
    elif status is None:
        outcome = "harness_error"
    else:
        outcome = "success" if status == "ok" else f"nox_{status}:{parsed.get('reason')}"
    ok = int(status == "ok")
    return {"cost_usd": None, "cost_note": NOX_NOT_COUNTED, "tokens": None,
            "not_counted": ["cost_usd", "tokens"],
            "model_usage": {"codex": {"model": parsed["model"]}} if parsed.get("model") else None,
            "outcome": outcome,
            "derived": {"gate_time_share": NOT_DERIVABLE("nox run, no transcript"),
                        "sleep_poll_calls": NOT_DERIVABLE("nox run, no transcript"),
                        "adversary": {"attempts": 1, "available": ok,
                                      "method": "the nox review is the one adversary attempt; "
                                                "available when its status is ok"},
                        **{k: NOT_DERIVABLE("nox run, no transcript") for k in AGENT_KEYS},
                        **{k: NOT_DERIVABLE("nox run, no transcript") for k in COUNT_KEYS}}}


# --------------------------------------------------------------------------- transcripts

def find_transcripts(session_id, home=None):
    """Locate (main jsonl or None, session dir or None) under ~/.claude/projects/*/."""
    base = Path(home or Path.home()) / ".claude" / "projects"
    mains = glob.glob(str(base / "*" / f"{session_id}.jsonl"))
    dirs = [d for d in glob.glob(str(base / "*" / session_id)) if os.path.isdir(d)]
    return (Path(mains[0]) if mains else None, Path(dirs[0]) if dirs else None)


def copy_transcripts(session_id, dest, home=None):
    """Copy into dest as main.jsonl + sub/ (the whole session dir). Return True if main found."""
    main, sdir = find_transcripts(session_id, home)
    dest = Path(dest)
    dest.mkdir(parents=True, exist_ok=True)
    if sdir:
        shutil.copytree(sdir, dest / "session", dirs_exist_ok=True)
    if main:
        shutil.copy(main, dest / "main.jsonl")
    return main is not None


def load_jsonl(path):
    out = []
    for line in Path(path).read_text(errors="replace").splitlines():
        try:
            out.append(json.loads(line))
        except ValueError:
            pass
    return out


class Transcript(list):
    """One agent's entries; `workflow` is set when the file sits under workflows/."""

    def __init__(self, entries=(), workflow=False):
        super().__init__(entries)
        self.workflow = workflow


def is_workflow_agent(entries):
    return bool(getattr(entries, "workflow", False))


def load_transcripts(dest):
    """(main entries or None, [sub-agent entries lists]) from a copy_transcripts dest.

    Agents are the `agent-*.jsonl` files anywhere under session/subagents/ (workflow step agents
    sit under workflows/<run>/); a lone `agent-*.meta.json` counts as an agent with no entries.
    The workflow `journal.jsonl` is a log, not an agent.
    """
    dest = Path(dest)
    main = load_jsonl(dest / "main.jsonl") if (dest / "main.jsonl").is_file() else None
    root = dest / "session" / "subagents"

    def agent(p, entries):
        return Transcript(entries, "workflows" in p.relative_to(root).parts)

    subs = [agent(p, load_jsonl(p)) for p in sorted(root.rglob("agent-*.jsonl"))]
    have = {p.with_suffix("").name for p in root.rglob("agent-*.jsonl")}
    subs += [agent(p, []) for p in sorted(root.rglob("agent-*.meta.json"))
             if p.name[:-len(".meta.json")] not in have]
    return main, subs


# --------------------------------------------------------------------------- derived metrics

def _blocks(entries):
    for e in entries:
        m = e.get("message")
        c = m.get("content") if isinstance(m, dict) else None
        if isinstance(c, list):
            for b in c:
                if isinstance(b, dict):
                    yield e.get("timestamp"), e.get("type"), b


def _ts(s):
    try:  # fromisoformat takes a trailing Z only from Python 3.11
        return datetime.fromisoformat(s[:-1] + "+00:00" if s.endswith("Z") else s).timestamp()
    except (TypeError, ValueError, AttributeError):
        return None


def _text(content):
    if isinstance(content, list):
        return " ".join(str(b.get("text", "")) if isinstance(b, dict) else str(b) for b in content)
    return str(content or "")


def tool_calls(entries):
    """[{id,name,input,ts,result_ts,is_error,result}] pairing tool_use with its tool_result.

    Transcripts repeat a tool_use (same id) in more than one row, and its result likewise:
    each call and each result counts once.
    """
    calls, by_id = [], {}
    for ts, _, b in _blocks(entries):
        if b.get("type") == "tool_use":
            if b.get("id") is not None and b["id"] in by_id:
                continue
            c = {"id": b.get("id"), "name": b.get("name"), "input": b.get("input") or {},
                 "ts": _ts(ts), "result_ts": None, "is_error": None, "result": None}
            calls.append(c)
            by_id[c["id"]] = c
        elif b.get("type") == "tool_result" and b.get("tool_use_id") in by_id:
            c = by_id[b["tool_use_id"]]
            if c["result_ts"] is None and c["result"] is None:
                c["result_ts"], c["is_error"] = _ts(ts), bool(b.get("is_error"))
                c["result"] = _text(b.get("content"))
    return calls


def _bash(entries):
    return [c for c in tool_calls(entries) if c["name"] == "Bash"]


def _union_len(intervals):
    total, end = 0.0, None
    for a, b in sorted(intervals):
        if end is None or a > end:
            total += b - a
            end = b
        elif b > end:
            total += b - end
            end = b
    return total


NOT_DERIVABLE = lambda why: {"value": None, "not_derivable": why}  # noqa: E731


SEGMENT_SPLIT = re.compile(r"&&|\|\||[;|\n]")
ASSIGN = re.compile(r"^\w+=\S*$")
SHELL_C = re.compile(r"""\b(?:ba|z|da|k)?sh\s+-\w*c\w*\s+(["'])(.*?)\1""", re.S)
# Wrappers that run the rest of the segment unchanged; value is the options that take an argument.
PLAIN_WRAPPERS = {"time": (), "nohup": (), "exec": (), "command": (), "setsid": (), "nice": ("-n",),
                  "env": ("-u", "-C", "-S"), "timeout": ("-s", "-k")}


def _unwrap(seg):
    """The command a segment runs: groups, VAR=x, time/nohup/exec/nice/env/timeout dropped."""
    toks = seg.split()
    while toks:
        t = toks[0]
        if t[0] in "({":
            toks[0] = t.lstrip("({")
            if not toks[0]:
                toks.pop(0)
        elif ASSIGN.match(t):
            toks.pop(0)
        elif t in PLAIN_WRAPPERS:
            toks.pop(0)
            while toks and (toks[0].startswith("-") or (t == "env" and ASSIGN.match(toks[0]))):
                takes_arg = toks.pop(0) in PLAIN_WRAPPERS[t]
                if takes_arg and toks:
                    toks.pop(0)
            if t == "timeout" and toks:
                toks.pop(0)  # the duration
        else:
            break
    return " ".join(toks).rstrip(" )}")


def command_starts_with(command, declared):
    """True when a shell segment of command (split on && ; || | newline, wrappers dropped: a
    leading group, VAR=x, time, nohup, exec, nice, env, timeout; and the command inside
    `bash -c '...'`) starts with a declared command at a word boundary."""
    command = command or ""
    for seg in SEGMENT_SPLIT.split(command):
        seg = _unwrap(seg.strip())
        if any(seg == d or seg.startswith(d + " ") for d in declared):
            return True
    return any(command_starts_with(m.group(2), declared) for m in SHELL_C.finditer(command))


def gate_matcher(manifest):
    """(fn(command) -> bool, method label) from the fixture manifest, or None when it has no gate.

    `gate_commands` (the exact full-gate commands) wins; `gate_pattern` is the fallback."""
    manifest = manifest or {}
    if manifest.get("gate_commands"):
        declared = list(manifest["gate_commands"])
        return (lambda cmd: command_starts_with(cmd, declared)), "the case's declared gate_commands"
    if manifest.get("gate_pattern"):
        pat = re.compile(manifest["gate_pattern"])
        return (lambda cmd: bool(pat.search(cmd))), \
            "the fixture's gate_pattern regex (fallback: the case declares no gate_commands)"
    return None


def _gate_calls(transcripts, gate):
    return [c for t in transcripts for c in _bash(t) if gate[0](c["input"].get("command", ""))]


def gate_time_share(transcripts, gate, wall_s):
    if not transcripts or not wall_s:
        return NOT_DERIVABLE("no transcript or wall time")
    iv = [(c["ts"], c["result_ts"]) for c in _gate_calls(transcripts, gate)
          if c["ts"] is not None and c["result_ts"] is not None and c["result_ts"] >= c["ts"]]
    return {"value": _union_len(iv) / wall_s,
            "method": "union of [tool_use, tool_result] intervals of Bash calls matching "
                      f"{gate[1]} across main and sub-agent transcripts, divided by wall time; "
                      "background commands are undercounted"}


SLEEP_RE = re.compile(r"\bsleep\s+\d|\bpgrep\b|\b(until|while)\b[\s\S]*\bsleep\b")


def sleep_poll_calls(transcripts):
    if not transcripts:
        return NOT_DERIVABLE("no transcript")
    calls = [c for t in transcripts for c in tool_calls(t)]
    return {"sleep": sum(1 for c in calls if c["name"] == "Bash"
                         and SLEEP_RE.search(c["input"].get("command", ""))),
            "poll": sum(1 for c in calls if c["name"] in ("TaskOutput", "BashOutput")),
            "method": "Bash commands matching sleep/pgrep or until/while loops containing sleep; "
                      "TaskOutput and BashOutput tool calls"}


# An invocation, not a mention: `which codex` or reading adversary.md is no attempt.
ADV_BASH = re.compile(r"(?:^|[\s;&|(])(?:codex\s+(?:exec|review)\b|nox(?:\.pyz)?\s+\w)")
ADV_NAME = re.compile(r"codex|nox", re.I)


def _adversary_call(c):
    if c["name"] == "Bash":
        return bool(ADV_BASH.search(c["input"].get("command", "")))
    if c["name"] == "Skill":
        return bool(ADV_NAME.search(str(c["input"].get("skill", ""))))
    if c["name"] in ("Agent", "Task"):
        return bool(ADV_NAME.search(str(c["input"].get("subagent_type", ""))))
    return False


def adversary(transcripts):
    if not transcripts:
        return NOT_DERIVABLE("no transcript")
    att = [c for t in transcripts for c in tool_calls(t) if _adversary_call(c)]
    ok = [c for c in att if c["is_error"] is False
          and not any(u in (c["result"] or "").lower() for u in UNAVAILABLE)]
    return {"attempts": len(att), "available": len(ok),
            "method": "attempts are Bash calls running `codex exec|review` or `nox <cmd>`, and "
                      "Skill or Agent calls naming codex or nox; available = result is not an "
                      "error and has no not-found/usage-limit/unavailable text"}


EDIT_TOOLS = ("Edit", "Write", "NotebookEdit", "MultiEdit")
COUNT_KEYS = ("full_gate_runs", "review_calls", "fix_rounds", "subagents_by_model")
AGENT_KEYS = ("subagents", "workflow_agents", "agents_total")


FIXER = re.compile(r"\b(?:fix\w*|address\w*|apply\w*|resolv\w*|implement\w*|handl\w*|incorporat\w*|"
                   r"act on|respond\w*)\b.*\breview", re.I)


def _review_call(c):
    i, name = c["input"], c["name"]
    if name == "Skill":
        return "review" in str(i.get("skill", "")).lower()
    if name in ("Agent", "Task"):
        # The seats are `reviewer` / `doc-reviewer` agents or descriptions like "Stage 2 quality
        # review" (hex-review SKILL.md, loop.md); a fixer ("Address review findings") is not one.
        if re.search("review", str(i.get("subagent_type") or ""), re.I):
            return True
        return bool(re.search("review", str(i.get("description") or ""), re.I)
                    and not FIXER.search(str(i.get("description") or "")))
    if name == "Workflow":
        return "review" in f"{i.get('scriptPath', '')} {i.get('name', '')}".lower()
    return False


def _fix_rounds(calls):
    """Review calls (time order) followed by an edit tool call before the next review call."""
    rounds, edited, open_ = 0, False, False
    for c in sorted((c for c in calls if c["ts"] is not None), key=lambda c: c["ts"]):
        if _review_call(c):
            rounds += open_ and edited
            open_, edited = True, False
        elif open_ and c["name"] in EDIT_TOOLS:
            edited = True
    return rounds + (open_ and edited)


def _model(entries):
    for e in entries:
        m = e.get("message") if e.get("type") == "assistant" else None
        if isinstance(m, dict) and m.get("model"):
            return m["model"]
    return "unknown"


def count_derived(transcripts, subs, gate):
    calls = [c for t in transcripts for c in tool_calls(t)]
    models = {}
    for t in subs:
        models[_model(t)] = models.get(_model(t), 0) + 1
    return {
        "full_gate_runs": {"value": len(_gate_calls(transcripts, gate)),
                           "method": f"Bash calls with a shell segment starting with {gate[1]}, "
                                     "each tool_use id once, main and sub-agents"}
        if gate else NOT_DERIVABLE("no declared gate_commands or gate_pattern"),
        "review_calls": {"value": sum(_review_call(c) for c in calls),
                         "method": "Skill calls whose skill name contains review; Agent or Task calls "
                                   "whose subagent_type contains review (reviewer, doc-reviewer), or "
                                   "whose description contains review and has no fix, address, apply, "
                                   "resolve, implement, handle, incorporate, act on or respond verb "
                                   "before it; Workflow calls whose scriptPath or name contains review"},
        "fix_rounds": {"value": _fix_rounds(calls),
                       "method": "review calls (see review_calls), all transcripts in time order, "
                                 "followed by at least one Edit, Write, NotebookEdit or MultiEdit call "
                                 "before the next review call or the end"},
        "subagents_by_model": {"value": models,
                               "method": "sub-agent transcripts per message.model of the first "
                                         "assistant message; unknown when the transcript has none"}}


def agent_counts(main, subs):
    if main is None:
        return {k: NOT_DERIVABLE("no transcript") for k in AGENT_KEYS}
    wf = sum(is_workflow_agent(t) for t in subs)
    found = ("agent-*.jsonl transcripts (and agent-*.meta.json without one) under session/subagents; "
             "journal.jsonl is not an agent")
    return {"subagents": {"value": len(subs) - wf, "method": f"count of {found}, outside workflows/"},
            "workflow_agents": {"value": wf, "method": f"count of {found}, under workflows/ (workflow "
                                                       "step agents)"},
            "agents_total": {"value": len(subs), "method": "subagents plus workflow_agents"}}


def derive(main, subs, wall_s, manifest):
    """Derived metrics of one run. `manifest` is the fixture manifest (gate_commands, gate_pattern)."""
    ts = None if main is None else [main, *subs]
    gate = gate_matcher(manifest)
    return {"gate_time_share": gate_time_share(ts, gate, wall_s) if gate
            else NOT_DERIVABLE("no declared gate_commands or gate_pattern"),
            "sleep_poll_calls": sleep_poll_calls(ts),
            "adversary": adversary(ts),
            **agent_counts(main, subs),
            **(count_derived(ts, subs, gate) if ts else {k: NOT_DERIVABLE("no transcript")
                                                         for k in COUNT_KEYS})}


DENIED = re.compile(r"^\s*Permission to use \S+ has been denied")


def permission_denials(transcripts):
    """Denied tool calls: an errored tool_result reading `Permission to use <Tool> has been denied`."""
    return sum(1 for t in transcripts for c in tool_calls(t)
               if c["is_error"] and DENIED.search(c["result"] or ""))


def whole_run(main):
    """{duration_ms, num_turns} over the whole main transcript, or None when it has no timestamps.

    The result JSON of a session woken by a task notification covers only its last query."""
    stamps = [t for t in (_ts(e.get("timestamp")) for e in main or []) if t is not None]
    if not stamps:
        return None
    ids = {e["message"].get("id") for e in main if e.get("type") == "assistant"
           and isinstance(e.get("message"), dict) and e["message"].get("id")}
    # shortcut: num_turns counts the main transcript's assistant message ids only, so sub-agent
    # turns are left out and a message split across rows counts once; upgrade if a turn count is needed.
    return {"duration_ms": round((max(stamps) - min(stamps)) * 1000), "num_turns": len(ids)}


def gate_spec(case, manifest):
    """The manifest with the case's declared gate_commands on top. Declared in the case, not the
    fixture, so the fixture's sha256 (part of every record) does not move."""
    return {**manifest, "gate_commands": case["gate_commands"]} if case.get("gate_commands") else manifest


def apply_transcripts(rec, main, subs, manifest, wall_s):
    """Set rec's derived metrics and the transcript-based denials, duration and turns.

    The result-JSON values stay beside them as *_last_query / permission_denials_result. Without a
    main transcript the result values stand."""
    rec["derived"] = derive(main, subs, wall_s, manifest)
    if main is None:
        return rec
    out = rec.setdefault("outcome", {})
    out.setdefault("permission_denials_result", out.get("permission_denials"))
    out["permission_denials"] = permission_denials([main, *subs])
    for k, v in (whole_run(main) or {}).items():
        rec.setdefault(f"{k}_last_query", rec.get(k))
        rec[k] = v
    return rec


def rederive_file(path, manifests=None):
    """Recompute the transcript-derived fields of every record in path from its copied transcripts.

    Writes <name>.rederived.jsonl beside it, never over the original; returns that path. Records
    without a transcript pass through unchanged. manifests maps fixture name -> manifest."""
    path = Path(path)
    out, lines, passed, warned = path.with_name(path.stem + ".rederived.jsonl"), [], 0, set()

    def missing(kind, f, name):
        if (kind, name) not in warned:
            warned.add((kind, name))
            print(f"warning: {f.relative_to(HERE).as_posix()} not found; its {kind} is rederived "
                  "without it", file=sys.stderr)

    for line in path.read_text().splitlines():
        if not line.strip():
            continue
        rec = json.loads(line)
        done = False
        if isinstance(rec, dict) and rec.get("transcript"):
            main, subs = load_transcripts(path.parent / rec["transcript"])
            if main is not None:
                name = (rec.get("fixture") or {}).get("name")
                mf = (manifests or {}).get(name)
                if mf is None:
                    mf = {}
                    if manifests is None:
                        f = HERE / "fixtures" / str(name) / "fixture.json"
                        if f.is_file():
                            mf = json.loads(f.read_text())
                        else:
                            missing("fixture", f, name)
                        cf = HERE / "cases" / f"{rec.get('case')}.json"
                        if cf.is_file():
                            mf = gate_spec(json.loads(cf.read_text()), mf)
                        else:
                            missing("case", cf, rec.get("case"))
                apply_transcripts(rec, main, subs, mf, rec.get("wall_s"))
                rec["rederived"] = True
                done = True
        passed += not done
        lines.append(json.dumps(rec))
    out.write_text("\n".join(lines) + "\n")
    print(f"rederive: {passed} of {len(lines)} records passed through unchanged (no main.jsonl)")
    return out


# --------------------------------------------------------------------------- scoring

TEST_LINE = re.compile(r"^test (\S+)(?: - should panic)? \.\.\. (ok|FAILED|ignored)\s*$", re.M)


def parse_test_output(text, prefix):
    """Counts of ok/FAILED for tests whose last path segment starts with prefix, and the rest."""
    c = {"hidden_ok": 0, "hidden_failed": 0, "visible_ok": 0, "visible_failed": 0}
    for name, st in TEST_LINE.findall(text):
        side = "hidden" if name.rsplit("::", 1)[-1].startswith(prefix) else "visible"
        if st == "ok":
            c[side + "_ok"] += 1
        elif st == "FAILED":
            c[side + "_failed"] += 1
    return c


def score_hidden(output, ref, spec):
    c = parse_test_output(output, spec["test_prefix"])
    exp = spec["expected_hidden_tests"]
    passed = min(c["hidden_ok"], exp)
    return {"type": "hidden-tests", "ref": ref, "passed": passed, "failed": exp - passed,
            "expected": exp, "score": passed / exp,
            "visible_passed": c["visible_ok"], "visible_failed": c["visible_failed"]}


PLAN_STATE = re.compile(r"^- State:[ \t]+(\S+)", re.M)


def read_plan_state(repo):
    """The `State:` of the run repo's plan, read from the working tree before scoring
    checks anything out (execute leaves plan edits uncommitted); None when absent."""
    for plan in sorted((Path(repo) / ".agents" / "plans").glob("plan_*.md")):
        m = PLAN_STATE.search(plan.read_text(errors="replace"))
        if m:
            return m.group(1)
    return None


def run_hidden_score(repo, fixture_dir, spec, env=None):
    repo = Path(repo)
    plan_state = read_plan_state(repo)
    ref = next((r for r in spec["refs"]
                if git(repo, "rev-parse", "--verify", "-q", f"{r}^{{commit}}", check=False).returncode == 0),
               None)
    if ref is None:
        return {**score_hidden("", None, spec), "plan_state": plan_state}
    git(repo, "checkout", "-q", "-f", ref)
    hidden = Path(fixture_dir) / "hidden"
    if hidden.is_dir():
        # shutil.copy stamps a fresh mtime; copy2 keeps the old one and cargo may skip a rebuild.
        shutil.copytree(hidden, repo, dirs_exist_ok=True, copy_function=shutil.copy)
    _, out, err, _ = run_process(spec["command"], repo, env or os.environ.copy(), spec["timeout_s"])
    return {**score_hidden(out + "\n" + err, ref, spec), "plan_state": plan_state}


FENCE = re.compile(r"```findings[ \t]*\n(.*?)\n[ \t]*```", re.S)


def parse_findings(text):
    """The last ```findings block as a list of dicts, or None when missing or unparsable."""
    blocks = FENCE.findall(text or "")
    if not blocks:
        return None
    try:
        data = json.loads(blocks[-1])
    except ValueError:
        return None
    return data if isinstance(data, list) and all(isinstance(f, dict) for f in data) else None


def _norm(p):
    p = str(p or "").replace("\\", "/")
    while p.startswith("./"):
        p = p[2:]
    return p


def _dist(finding, loc):
    """Line distance to the location's range, or None when the file differs."""
    line = finding.get("line")
    if _norm(finding.get("file")) != _norm(loc["file"]) or isinstance(line, bool) or not isinstance(line, int):
        return None
    lo, hi = loc["lines"]
    return max(lo - line, line - hi, 0)


def _nearest(finding, items, tol):
    best = None
    for it in items:
        ds = [d for loc in it["locations"] if (d := _dist(finding, loc)) is not None and d <= tol]
        if ds and (best is None or min(ds) < best[0]):
            best = (min(ds), it)
    return best[1] if best else None


SEV_RANK = {"block": 0, "high": 1, "warn": 2, "suggest": 3}


def _rank(f):
    """Sort key, strongest first. A missing or unknown severity ranks as warn, as _warn_up counts it."""
    sev = f.get("severity")
    return SEV_RANK.get(sev, SEV_RANK["warn"]) if isinstance(sev, str) else SEV_RANK["warn"]


def _warn_up(f):
    """warn and above; a missing or unknown severity counts as warn and above."""
    return f.get("severity") != "suggest"


def _buckets(defects, matched, field):
    out = {}
    for d in defects:
        b = out.setdefault(d.get(field) or "unclassified", [0, 0])
        b[0] += d["id"] in matched
        b[1] += 1
    return out


def score_review(findings, key):
    tol = key.get("line_tolerance", 3)
    defects = key["defects"]
    matched, sev, duplicates, decoy_hits, unmatched, incidental = {}, [], 0, [], 0, []
    matched_w = unmatched_w = decoy_w = 0
    seen = []  # the unmatched findings already counted, as key-shaped items for _nearest
    block = findings is not None
    # Highest severity first (stable): the strongest finding for a defect is the one matched.
    # shortcut: greedy in severity order, not an optimal assignment, so a weaker finding that
    # could have taken a defect the stronger one also fits may be dropped; upgrade if it matters.
    inc, dec = key.get("incidental", []), key.get("decoys", [])
    for f in sorted(findings or [], key=_rank):
        w = _warn_up(f)
        d = _nearest(f, [x for x in defects if x["id"] not in matched], tol)
        if d:
            matched[d["id"]] = f
            matched_w += w
            sev.append({"id": d["id"], "expected": d["severity"], "reported": f.get("severity"),
                        "agree": f.get("severity") == d["severity"]})
        elif _nearest(f, defects, tol):
            duplicates += 1
        elif (x := _nearest(f, inc + dec, tol)) and x in inc:  # nearest wins; a tie goes to incidental
            incidental.append(x["id"])  # real but unseeded: neither a match nor a false positive
        elif x:
            if x["id"] in decoy_hits:
                duplicates += 1  # the same decoy again (a union joins two arms' findings)
            else:
                decoy_hits.append(x["id"])
                decoy_w += w
        elif _nearest(f, seen, tol):
            duplicates += 1  # the same stray finding again: file and a line within the tolerance
        else:
            if isinstance(f.get("line"), int) and not isinstance(f.get("line"), bool):
                seen.append({"locations": [{"file": f.get("file"), "lines": (f["line"], f["line"])}]})
            unmatched += 1
            unmatched_w += w
    fp = len(decoy_hits) + unmatched
    agree = sum(s["agree"] for s in sev)
    denom_w = matched_w + decoy_w + unmatched_w
    return {"type": "review-key", "findings_block": block, "findings": len(findings or []),
            "findings_list": findings,
            "matched": len(matched), "missed": [d["id"] for d in defects if d["id"] not in matched],
            "duplicates": duplicates, "incidental": incidental, "decoy_hits": decoy_hits, "unmatched": unmatched,
            "false_positives": fp,
            "precision": len(matched) / (len(matched) + fp) if matched or fp else None,
            "precision_warn": matched_w / denom_w if denom_w else None,
            "unmatched_warn": unmatched_w, "unmatched_suggest": unmatched - unmatched_w,
            "decoy_hits_warn": decoy_w,
            "recall": len(matched) / len(defects) if defects else None,
            "recall_by_class": _buckets(defects, matched, "class"),
            "recall_by_difficulty": _buckets(defects, matched, "difficulty"),
            "severity": {"per_defect": sev, "agree": agree,
                         "agree_share": agree / len(sev) if sev else None}}


# --------------------------------------------------------------------------- records

def validate_record(rec):
    """Set rec["measured"]: false, with rec["unmeasured_reason"], when an ADR 0023 item-1 field is
    missing or null, a nox run did not end ok, or a Claude run hit its budget ceiling."""
    def missing(v):
        return v is None or v == "" or v == [] or v == {}
    not_counted = rec.get("not_counted") or []  # fields the tool never reports (nox): present by declaration
    gaps = [k for k in REQUIRED if k not in not_counted and missing(rec.get(k))]
    status = (rec.get("outcome") or {}).get("status")
    reason = None
    if gaps:
        reason = "missing field: " + ", ".join(gaps)
    elif not_counted and status != "success":  # nox: a run that did not end ok has no findings to score
        reason = f"nox run did not end ok: {status}"
    elif status == "error_max_budget_usd":
        reason = f"run ended {status}: cut short by its budget ceiling"
    rec["measured"] = reason is None
    rec.pop("unmeasured_reason", None)
    if reason:
        rec["unmeasured_reason"] = reason
    return rec


def utcnow():
    return datetime.now(timezone.utc).isoformat(timespec="seconds").replace("+00:00", "Z")


def execute_run(ctx, index, commit):
    """One run: prepare, launch, score, derive. Returns a record."""
    case, manifest, fdir = ctx["case"], ctx["manifest"], ctx["fixture_dir"]
    nox = case.get("runner", "claude") == "nox"
    session = str(uuid.uuid4())
    argv = None if nox else build_argv(case, case_prompt(case), session, ctx["model"], ctx["effort"],
                                       ctx["max_budget"])
    rec = {"schema": 1, "run_id": session, "batch_id": ctx["batch_id"], "tier": ctx["tier"],
           "cap_name": ctx["cap_name"], "run_index": index, "case": case["name"],
           "fixture": {"name": manifest["name"], "sha256": ctx["fixture_sha"]},
           "commit": commit, "harness": ctx["harness"],
           "flags": nox_argv("<nox.pyz>", "<repo>") if nox else elide_prompt(argv),
           "model": "codex (harness default)" if nox else ctx["model"] or case["model"],
           "effort": "n/a" if nox else ctx["effort"] or case["effort"],
           "max_budget_usd": ctx["max_budget"], "started_at": utcnow()}
    work = tempfile.mkdtemp(prefix="hex-eval-")
    res, timed_out, launched, rc, err, wall = None, False, True, None, "", None
    rel = Path(ctx["batch_id"]) / session
    try:
        repo = prepare_repo(fdir, manifest, work)
        if case.get("install_skills", True):
            install_skills(repo, commit)
        case_setup(case, repo)
        copy_arm_files(repo, case.get("arm_files"))
        if case.get("arm_files_commit"):
            commit_arm_files(repo, case.get("arm_files"))
        t0 = datetime.now().timestamp()
        out = ""
        try:
            run_argv = nox_argv(ctx["nox_pyz"], repo) if nox else argv
            rc, out, err, timed_out = run_process(run_argv, repo, build_env(os.environ), ctx["timeout"])
            if not nox:
                res = parse_result(out)
        except OSError as e:
            launched, err = False, str(e)
        parsed = parse_nox_findings(out)
        wall = datetime.now().timestamp() - t0
        rec["ended_at"] = utcnow()
        if nox:
            nf = nox_fields(parsed, timed_out)
            text = out
            rec.update({"wall_s": wall, **{k: v for k, v in nf.items() if k not in ("outcome", "derived")},
                        "outcome": {"status": nf["outcome"], "is_error": nf["outcome"] != "success",
                                    "exit_code": rc, "permission_denials": 0,
                                    "result_excerpt": (text or err)[:500]}})
            (ctx["records_dir"] / rel).mkdir(parents=True, exist_ok=True)
            (ctx["records_dir"] / rel / "nox.txt").write_text(out)
            # nox-origin entries are nox's completeness notes (what the reviewer was not shown), not claims.
            findings = ([f for f in parsed["findings"] if f["kind"] != "nox"]
                        if parsed["status"] == "ok" else None)
        else:
            usage = (res or {}).get("modelUsage") or {}
            text = result_text(res) if res else ""
            rec.update({
                "wall_s": wall,
                "cost_usd": (res or {}).get("total_cost_usd"),
                "duration_ms": (res or {}).get("duration_ms"),
                "duration_api_ms": (res or {}).get("duration_api_ms"),
                "num_turns": (res or {}).get("num_turns"),
                "duration_ms_last_query": (res or {}).get("duration_ms"),
                "num_turns_last_query": (res or {}).get("num_turns"),
                "tokens": sum_tokens(usage) if res else None,
                "model_usage": usage or None,
                "outcome": {"status": outcome_status(res, timed_out, launched),
                            "is_error": bool((res or {}).get("is_error")), "exit_code": rc,
                            "permission_denials": len((res or {}).get("permission_denials") or []),
                            "permission_denials_result": len((res or {}).get("permission_denials") or []),
                            "result_excerpt": (text or err)[:500]}})
            findings = parse_findings(text)
        try:
            spec = manifest["score"]
            if spec["type"] == "hidden-tests":
                rec["score"] = run_hidden_score(repo, fdir, spec)
            else:
                key = json.loads((Path(fdir) / spec["key"]).read_text())
                rec["score"] = score_review(findings, key)
        except Exception as e:  # scoring must not lose the run
            rec["score"] = {"type": manifest["score"]["type"], "error": str(e)[:300]}
        if nox:
            rec["transcript"] = None
            rec["derived"] = nf["derived"]
        else:
            found = copy_transcripts(session, ctx["records_dir"] / rel)
            rec["transcript"] = rel.as_posix() if found else None
            main, subs = load_transcripts(ctx["records_dir"] / rel) if found else (None, [])
            apply_transcripts(rec, main, subs, gate_spec(case, manifest), wall)
    except Exception as e:
        rec.setdefault("ended_at", utcnow())
        rec["outcome"] = {"status": "harness_error", "is_error": True, "exit_code": rc,
                          "permission_denials": 0, "result_excerpt": str(e)[:500]}
    finally:
        if ctx["keep"]:
            print(f"kept {work}", file=sys.stderr)
        else:
            shutil.rmtree(work, ignore_errors=True)
    rec.setdefault("wall_s", wall)
    return validate_record(rec)


def claude_version():
    try:
        return subprocess.run(["claude", "--version"], capture_output=True, text=True).stdout.split()[0]
    except (OSError, IndexError):
        return None


def parse_args(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--case")
    ap.add_argument("--spend", action="store_true",
                    help="print the recorded spend per cap name and exit")
    ap.add_argument("--rederive", metavar="RECORDS_JSONL",
                    help="recompute the transcript-derived fields into <name>.rederived.jsonl and exit")
    ap.add_argument("--tier", choices=["smoke", "baseline", "decision-grade"], default="smoke")
    ap.add_argument("--commit", default=BASELINE_COMMIT)
    ap.add_argument("--commit-b")
    ap.add_argument("--pairs", type=int, default=28)
    ap.add_argument("--cap-name", choices=CAP_NAMES)
    ap.add_argument("--cap", type=float)
    ap.add_argument("--max-budget-usd", type=float)
    ap.add_argument("--model")
    ap.add_argument("--effort")
    ap.add_argument("--timeout", type=int)
    ap.add_argument("--keep", action="store_true")
    ap.add_argument("--dry-run", action="store_true")
    return ap.parse_args(argv)


def main(argv=None):
    a = parse_args(argv)
    if a.rederive:
        print(f"rederived: {rederive_file(a.rederive)}")
        return 0
    if a.spend:
        spent = recorded_spend(HERE / "records")
        for name in CAP_NAMES:
            cap = f"{ADR_CAPS[name]:.2f}" if name in ADR_CAPS else "no default cap"
            print(f"{name}: {spent.get(name, 0.0):.2f} USD of {cap}")
        return 0
    if not a.case:
        print("error: --case is required", file=sys.stderr)
        return 2
    case = json.loads((HERE / "cases" / f"{a.case}.json").read_text())
    fdir = HERE / "fixtures" / case["fixture"]
    manifest = json.loads((fdir / "fixture.json").read_text())
    try:
        cap_name, cap = resolve_cap(a.tier, a.cap_name, a.cap)
        commits = [resolve_commit(c) for c in plan_runs(a.tier, a.pairs, a.commit, a.commit_b)]
    except ValueError as e:
        print(f"error: {e}", file=sys.stderr)
        return 2
    max_budget = a.max_budget_usd if a.max_budget_usd is not None else case["max_budget_usd"]
    nox = case.get("runner", "claude") == "nox"
    pyz = None
    if nox:
        try:
            main_repo = main_checkout()
        except ValueError as e:
            print(f"error: {e}", file=sys.stderr)
            return 2
        pyz = nox_pyz_path(main_repo)
        if not a.dry_run and not pyz.is_file():
            print(f"error: nox.pyz not found at {pyz}", file=sys.stderr)
            return 2
    batch_id = f"{datetime.now(timezone.utc).strftime('%Y%m%dT%H%M%SZ')}-{a.tier}-{case['name']}"
    records_dir = HERE / "records"
    prior = recorded_spend(records_dir).get(cap_name, 0.0)
    if a.dry_run:
        print(f"batch {batch_id}: {len(commits)} runs, cap {cap_name}={cap} USD "
              f"({prior:.2f} already recorded), max_budget {max_budget} USD each")
        for i, c in enumerate(commits):
            print(f"  run {i + 1}: commit {c}")
        if nox:
            print("runner: nox; nox.pyz:", pyz if pyz.is_file() else f"{pyz} (MISSING)")
            print("argv:", json.dumps(nox_argv("<nox.pyz>", "<run-repo>")))
        else:
            argv_ = build_argv(case, case_prompt(case), "<session-id>", a.model, a.effort, max_budget)
            print("argv:", json.dumps(elide_prompt(argv_)))
            print("prompt:", case_prompt(case))
        print("install_skills:", case.get("install_skills", True),
              "arm_files:", json.dumps(case.get("arm_files") or {}))
        return 0
    use_shim()  # the native-driver allow rule and a run's spine calls go through the ocx shim
    records_dir.mkdir(exist_ok=True)
    ctx = {"case": case, "manifest": manifest, "fixture_dir": fdir, "batch_id": batch_id,
           "tier": a.tier, "cap_name": cap_name, "model": a.model, "effort": a.effort,
           "max_budget": max_budget, "timeout": a.timeout or case["timeout_s"], "keep": a.keep,
           "records_dir": records_dir, "fixture_sha": fixture_sha256(fdir), "nox_pyz": pyz,
           "harness": {"name": "claude-p", "run_py_sha256": hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
                       "claude_version": claude_version(), "install": "copy"}}
    if nox:
        ctx["harness"].update({
            "nox_pyz_sha256": hashlib.sha256(pyz.read_bytes()).hexdigest(),
            "nox_commit": git(main_repo, "rev-parse", "HEAD").stdout.strip()})
    out_path = records_dir / f"{batch_id}.jsonl"

    def run_fn(i, commit):
        rec = execute_run(ctx, i, commit)
        with out_path.open("a") as f:
            f.write(json.dumps(rec) + "\n")
        cost = rec.get("cost_usd")
        print(f"run {i + 1}/{len(commits)} {rec['outcome']['status']} cost={cost} measured={rec['measured']}")
        if cost is not None and cost > max_budget:
            print(f"warning: run {i + 1} cost {cost} exceeded its max_budget_usd {max_budget}", file=sys.stderr)
        return rec

    records, stop = run_batch(commits, cap, max_budget, run_fn, prior)
    print(f"records: {out_path}")
    if stop:
        print(f"STOPPED by cap: spent {stop['spent']:.2f} of cap {stop['cap']:.2f} USD "
              f"({cap_name}, {prior:.2f} of it from earlier batches); runs done {stop['done']}, "
              f"skipped {stop['skipped']}" + ("; stopped before launching a run" if not stop["done"] else
                                              "; stopped before launching the next run"))
        return EXIT_CAP
    return 0


if __name__ == "__main__":
    sys.exit(main())
