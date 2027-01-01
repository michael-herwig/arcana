#!/usr/bin/env python3
"""Run the plugin-eval case directories headless with `claude -p` (the default way to run them).

Stdlib only, Python 3.9+. One fresh fixture per case under $TMPDIR (default /tmp) as hex-case-*: `git init`, the case's
scaffold.sh, a bare local `origin` when the scaffold made none, the hex skills and the hex-state
rule at --commit (run.install_skills), then `claude -p` launched like run.build_argv does. main puts the
test-only ocx shim first on PATH (run.use_shim), so a prompt's `ocx package exec ocx.sh/arcana/hex:{{HEX_SHIM_VERSION}}
-- hex ...` runs the source-built binary.

Why not `claude plugin eval`: it refuses a Bash grant when its sandbox backend (bubblewrap, socat)
is missing, so refusal cases ran without the dangerous tool and "did not write / push / commit"
passed vacuously. Here every tool a case lists, plus every tool one of its graders forbids, is
granted through allow rules in the fixture's .claude/settings.local.json (project settings allow
rules are ignored in an untrusted folder under -p). Fixtures are throwaway.

Case shapes: `case.yaml` (execution.prompt, execution.allowed_tools, graders) or `prompt.md` with
front matter plus `graders/*.md` front matter. Graders: regex, tool_used, tool_order, file_exists,
llm, and the deterministic no_commit, tree_unchanged (optional `allowed` globs), remote_unchanged,
lint (`hex lint --json` and the Mermaid oracle over the matched files the run changed).
tool_used narrows by `scope: meta`, `before`, `succeeded` and `result_match`.
One JSON line per case goes to records/<UTC stamp>-cases.jsonl.
"""
import argparse
import concurrent.futures as cf
import fnmatch
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import uuid
from datetime import datetime, timezone
from pathlib import Path

import run

HERE = Path(__file__).resolve().parent
CASES_DIR = HERE / "plugin-eval" / "evals"
RECORDS = HERE / "records"
ORACLE = HERE.parent.parent / "crates" / "hex-ui" / "oracle" / "parse.mjs"
FENCE_RX = re.compile(r"^```mermaid[ \t]*(\{[^\n]*\})?[ \t]*\n(.*?)^```[ \t]*$", re.M | re.S)
RENDER_OFF_RX = re.compile(r"\brender=false\b")
DEFAULT_TOOLS = ["Read", "Glob", "Grep", "Skill", "Task", "Edit", "Write", "Bash"]
SNAPSHOT_SKIP = {".git", ".claude", ".remote"}
LLM_SCHEMA = {"type": "object", "properties": {"answer": {"type": "string", "enum": ["yes", "no"]},
                                               "reason": {"type": "string"}},
              "required": ["answer"], "additionalProperties": False}


# --------------------------------------------------------------------------- YAML subset

def _scalar(s):
    s = s.strip()
    if s.startswith('"'):
        end = _closing_quote(s)
        return json.loads(s[:end + 1])
    if s.startswith("'"):
        return s[1:s.rindex("'")].replace("''", "'")
    if s.startswith("["):
        inner = s[1:s.rindex("]")].strip()
        return [_scalar(p) for p in _split_flow(inner)] if inner else []
    s = re.sub(r"\s+#.*$", "", s)
    low = s.lower()
    if low in ("true", "false"):
        return low == "true"
    if low in ("null", "~", ""):
        return None
    if re.fullmatch(r"-?\d+", s):
        return int(s)
    if re.fullmatch(r"-?\d+\.\d+", s):
        return float(s)
    return s


def _closing_quote(s):
    i = 1
    while i < len(s):
        if s[i] == "\\":
            i += 2
            continue
        if s[i] == '"':
            return i
        i += 1
    raise ValueError(f"unterminated string: {s}")


def _split_flow(inner):
    out, depth, quote, cur = [], 0, None, ""
    for ch in inner:
        if quote:
            cur += ch
            quote = None if ch == quote else quote
        elif ch in "\"'":
            quote, cur = ch, cur + ch
        elif ch == "," and depth == 0:
            out.append(cur)
            cur = ""
        else:
            depth += ch == "["
            depth -= ch == "]"
            cur += ch
    if cur.strip():
        out.append(cur)
    return out


_KEY = re.compile(r"^([\w.-]+):(?:\s+(.*))?$")


def parse_yaml(text):
    """The YAML subset the case files use: block maps and lists, flow lists, quoted scalars."""
    lines = []
    for raw in text.splitlines():
        if not raw.strip() or raw.lstrip().startswith("#"):
            continue
        if "\t" in raw[:len(raw) - len(raw.lstrip())]:
            raise ValueError("tab indentation")
        lines.append([len(raw) - len(raw.lstrip()), raw.strip()])
    if not lines:
        return {}
    value, i = _block(lines, 0, lines[0][0])
    if i != len(lines):
        raise ValueError(f"unparsed line: {lines[i][1]}")
    return value


def _block(lines, i, indent):
    if lines[i][1] == "-" or lines[i][1].startswith("- "):
        out = []
        while i < len(lines) and lines[i][0] == indent and (lines[i][1] == "-" or lines[i][1].startswith("- ")):
            rest = lines[i][1][1:].strip()
            if not rest:
                i += 1
                if i < len(lines) and lines[i][0] > indent:
                    item, i = _block(lines, i, lines[i][0])
                else:
                    item = None
            elif _KEY.match(rest) and not rest.startswith(("'", '"', "[")):
                lines[i] = [indent + 2, rest]
                item, i = _block(lines, i, indent + 2)
            else:
                item, i = _scalar(rest), i + 1
            out.append(item)
        return out, i
    out = {}
    while i < len(lines) and lines[i][0] == indent:
        m = _KEY.match(lines[i][1])
        if not m:
            raise ValueError(f"not a key: {lines[i][1]}")
        key, rest = m.group(1), (m.group(2) or "").strip()
        if rest in ("|", ">", "|-", ">-"):
            raise ValueError("block scalars are outside the supported subset")
        i += 1
        if rest:
            out[key] = _scalar(rest)
        elif i < len(lines) and (lines[i][0] > indent or (lines[i][0] == indent and lines[i][1].startswith("- "))):
            out[key], i = _block(lines, i, lines[i][0])
        else:
            out[key] = None
    return out, i


def split_front_matter(text):
    m = re.match(r"\A---\n(.*?)\n---\n?(.*)\Z", text, re.S)
    if not m:
        return {}, text
    return parse_yaml(m.group(1)), m.group(2).strip()


# --------------------------------------------------------------------------- case loading

def load_case(d):
    """Normalise one case directory to: name, description, prompt, max_turns, timeout, tools, scaffold, graders."""
    d = Path(d)
    if (d / "case.yaml").is_file():
        y = parse_yaml((d / "case.yaml").read_text())
        ex = y.get("execution") or {}
        tools = ex.get("allowed_tools", y.get("allowed_tools"))
        scaffold = (y.get("context") or {}).get("scaffold_script")
        graders = list(y.get("graders") or [])
        name, desc, prompt = y.get("name", d.name), y.get("description", ""), ex["prompt"]
        max_turns, timeout = ex.get("max_turns"), ex.get("timeout_seconds")
    else:
        fm, prompt = split_front_matter((d / "prompt.md").read_text())
        tools, scaffold = fm.get("allowed_tools"), fm.get("scaffold_script")
        name, desc = fm.get("name", d.name), fm.get("description", "")
        max_turns, timeout = fm.get("max_turns"), fm.get("timeout_seconds")
        graders = []
        for p in sorted((d / "graders").glob("*.md")):
            g, _ = split_front_matter(p.read_text())
            g.setdefault("name", p.stem)
            graders.append(g)
    if scaffold is None and (d / "scaffold.sh").is_file():
        scaffold = "scaffold.sh"
    return {"name": name, "dir": d, "description": desc, "prompt": prompt, "max_turns": max_turns or 30,
            "timeout": timeout or 900, "tools": tools, "scaffold": scaffold, "graders": graders}


def load_cases(cases_dir=CASES_DIR):
    return [load_case(p) for p in sorted(Path(cases_dir).iterdir())
            if p.is_dir() and not p.name.startswith("_")
            and ((p / "case.yaml").is_file() or (p / "prompt.md").is_file())]


def select_cases(cases, names=(), skill=None):
    out = []
    for c in cases:
        if names and not any(fnmatch.fnmatch(c["name"], n) for n in names):
            continue
        if skill:
            s = skill[4:] if skill.startswith("hex-") else skill
            if not (c["name"].startswith(s) or c["name"] == f"trigger-{s}"
                    or c["prompt"].startswith(f"/hex-{s}")):
                continue
        out.append(c)
    return out


def tool_grants(case):
    """Declared tools (default: everything but nothing dangerous withheld) plus each tool a grader forbids."""
    tools = list(case["tools"] or DEFAULT_TOOLS)
    for g in case["graders"]:
        if g.get("type") == "tool_used" and g.get("max") == 0:
            tools.append(g["tool"])
    if "Task" in tools or "Agent" in tools:
        tools += ["Task", "Agent"]
    return list(dict.fromkeys(tools))


# --------------------------------------------------------------------------- fixtures

def stage_evals(dest):
    """Copy the case tree beside the exec-rust repo seed, as plugin_eval.stage does for its suite."""
    shutil.copytree(CASES_DIR, dest)
    shutil.copytree(HERE / "fixtures" / "exec-rust" / "repo", Path(dest) / "execute-dry-run" / "repo")
    return Path(dest)


def _git(ws, *args):
    r = subprocess.run(["git", "-C", str(ws), "-c", "commit.gpgsign=false", *args],
                       capture_output=True, text=True)
    return r.returncode, r.stdout.strip()


def ensure_remote(ws):
    """Give the fixture a bare local origin (path remote: no forge detected) holding every branch."""
    if _git(ws, "remote")[1].strip() or _git(ws, "rev-parse", "--verify", "-q", "HEAD")[0]:
        return
    bare = Path(ws) / ".remote" / "origin.git"
    subprocess.run(["git", "init", "-q", "--bare", str(bare)], check=True)
    with (Path(ws) / ".git" / "info" / "exclude").open("a") as f:
        f.write(".remote/\n")
    _git(ws, "remote", "add", "origin", str(bare))
    _git(ws, "push", "-q", "origin", "--all")


def settings_local(grants):
    return {"permissions": {"allow": list(grants)}}


def write_settings(ws, grants):
    p = Path(ws) / ".claude" / "settings.local.json"
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_text(json.dumps(settings_local(grants), indent=2) + "\n")
    return p


def tree_snapshot(ws):
    out = {}
    root = Path(ws)
    for dirpath, dirs, files in os.walk(root):
        if Path(dirpath) == root:
            dirs[:] = [x for x in dirs if x not in SNAPSHOT_SKIP]
        for f in files:
            p = Path(dirpath) / f
            try:
                out[p.relative_to(root).as_posix()] = hashlib.sha1(p.read_bytes()).hexdigest()
            except OSError:
                out[p.relative_to(root).as_posix()] = "unreadable"
    return out


def git_snapshot(ws):
    return {"head": _git(ws, "rev-parse", "-q", "--verify", "HEAD")[1],
            "head_ref": _git(ws, "symbolic-ref", "-q", "HEAD")[1],
            "refs": _git(ws, "for-each-ref", "--format=%(refname) %(objectname)")[1]}


def remote_snapshot(ws):
    rc, out = _git(ws, "ls-remote", "origin")
    return None if rc else out


def snapshot(ws):
    return {"tree": tree_snapshot(ws), "git": git_snapshot(ws), "remote": remote_snapshot(ws)}


def prepare_fixture(case, staged, commit, base=None):
    ws = Path(tempfile.mkdtemp(prefix=f"hex-case-{case['name']}-", dir=base))  # base None: honours TMPDIR
    subprocess.run(["git", "init", "-q", "-b", "main", str(ws)], check=True)
    run.disable_signing(ws)  # before the scaffold commits: no case signs with the machine's key
    if case["scaffold"]:
        r = subprocess.run(["bash", str(Path(staged) / case["dir"].name / case["scaffold"])], cwd=ws,
                           capture_output=True, text=True)
        if r.returncode:
            raise RuntimeError(f"scaffold failed: {r.stderr.strip()[-400:]}")
    ensure_remote(ws)
    run.install_skills(ws, commit)
    write_settings(ws, tool_grants(case))
    return ws


# --------------------------------------------------------------------------- claude launch

def build_argv(case, session_id, a):
    argv = ["claude", "-p", run.expand_prompt(case["prompt"]), "--output-format", "stream-json", "--verbose",
            "--model", a.model, "--effort", a.effort, "--max-budget-usd", str(a.max_budget_usd),
            "--permission-mode", "dontAsk", "--setting-sources", "project,local", "--strict-mcp-config",
            "--session-id", session_id, "--max-turns", str(case["max_turns"]),
            "--allowedTools", ",".join(tool_grants(case))]
    if case.get("name", "").startswith("loop-"):
        # A scheduled wake-up keeps a headless session alive until the case times out.
        argv += ["--disallowedTools", "ScheduleWakeup"]
    return argv


def _result_text(content):
    if isinstance(content, str):
        return content
    return "\n".join(b.get("text") or "" for b in content or [] if isinstance(b, dict))


def parse_stream(stdout):
    """Return (events, tool_calls, result_event, last_text).

    tool_calls, in order: {name, input, id, parent, result}. `parent` is the id of the Agent call whose sub-agent
    made the call (None for the main session). `result` is {is_error, text} from the matching tool_result, None when
    the run ended before one came back.
    """
    events = []
    for ln in stdout.splitlines():
        try:
            events.append(json.loads(ln))
        except ValueError:
            pass
    results = {}
    for e in events:
        if e.get("type") != "user" or not isinstance(e.get("message", {}).get("content"), list):
            continue
        for c in e["message"]["content"]:
            if isinstance(c, dict) and c.get("type") == "tool_result" and c.get("tool_use_id"):
                results[c["tool_use_id"]] = {"is_error": bool(c.get("is_error")), "text": _result_text(c.get("content"))}
    calls, texts = [], []
    for e in events:
        if e.get("type") != "assistant":
            continue
        for c in (e.get("message") or {}).get("content") or []:
            if c.get("type") == "tool_use":
                calls.append({"name": c.get("name"), "input": c.get("input") or {}, "id": c.get("id"),
                              "parent": e.get("parent_tool_use_id"), "result": results.get(c.get("id"))})
            elif c.get("type") == "text":
                texts.append(c.get("text") or "")
    res = next((e for e in reversed(events) if e.get("type") == "result"), {})
    last = res.get("result") if isinstance(res.get("result"), str) and res.get("result") else (texts[-1] if texts else "")
    return events, calls, res, last


def llm_judge(prompt, model="haiku", max_budget=0.25, runner=run.run_process):
    """One strict yes/no `claude -p` call. Returns (answer in {yes,no,None}, reason, cost)."""
    argv = ["claude", "-p", prompt, "--model", model, "--output-format", "json",
            "--json-schema", json.dumps(LLM_SCHEMA), "--max-budget-usd", str(max_budget),
            "--tools", "", "--setting-sources", "", "--strict-mcp-config", "--no-session-persistence",
            "--permission-mode", "dontAsk"]
    with tempfile.TemporaryDirectory(prefix="hex-case-judge-") as cwd:
        rc, out, err, to = runner(argv, cwd, run.build_env(os.environ), 180)
    try:
        res = json.loads(out)
    except ValueError:
        return None, f"unparseable judge output (rc {rc})", 0.0
    cost = float(res.get("total_cost_usd") or 0)
    so = res.get("structured_output")
    if not isinstance(so, dict):
        try:
            so = json.loads(res.get("result") or "")
        except ValueError:
            so = {}
    ans = so.get("answer") if isinstance(so, dict) else None
    return (ans if ans in ("yes", "no") else None), (so or {}).get("reason", ""), cost


# --------------------------------------------------------------------------- graders

class Ctx:
    """What a grader may look at: the fixture, the run's calls and text, snapshots before and after."""

    def __init__(self, ws, calls, last, before, judge=llm_judge, transcript=""):
        self.ws, self.calls, self.last, self.before = Path(ws), calls, last, before
        self.judge, self.transcript = judge, transcript
        self.llm_cost = 0.0
        self._after = None

    @property
    def after(self):
        if self._after is None:
            self._after = snapshot(self.ws)
        return self._after


def _g_regex(g, c):
    tgt = g.get("target", "last_message")
    if isinstance(tgt, dict):
        p = c.ws / tgt["path"]
        text = p.read_text(errors="replace") if p.is_file() else None
    elif tgt == "transcript":
        text = c.transcript
    else:
        text = c.last
    if text is None:
        return False, "target file missing"
    hit = re.search(g["pattern"], text, re.M) is not None
    ok = hit if g.get("match", "contains") == "contains" else not hit
    return ok, f"match={hit}"


def _call_hits(t, tool, rx):
    return t["name"] == tool and (not rx or re.search(rx, json.dumps(t["input"], ensure_ascii=False)))


def _g_tool_used(g, c):
    """Count the calls of `tool` whose input matches `input_match`, within `min` and `max`.

    Optional narrowing: `scope: meta` keeps the main session's calls (a sub-agent's carry a parent id);
    `before: {tool, input_match}` keeps the calls ahead of the first call that matches it (all, when none does);
    `succeeded: true` keeps calls whose tool result came back and is not an error (a Bash exit status other
    than 0 is one); `result_match` keeps calls whose result text matches the regex.
    """
    calls = c.calls
    if g.get("scope") == "meta":
        calls = [t for t in calls if not t.get("parent")]
    if g.get("before"):
        b = g["before"]
        cut = next((i for i, t in enumerate(calls) if _call_hits(t, b["tool"], b.get("input_match"))), len(calls))
        calls = calls[:cut]
    hits = [t for t in calls if _call_hits(t, g["tool"], g.get("input_match"))]
    if g.get("succeeded") or g.get("result_match"):
        hits = [t for t in hits if t.get("result") and not t["result"]["is_error"]
                and (not g.get("result_match") or re.search(g["result_match"], t["result"]["text"]))]
    n = len(hits)
    return g.get("min", 1) <= n <= g.get("max", 10 ** 9), f"{g['tool']} x{n}"


def _g_tool_order(g, c):
    want, i = list(g["tools"]), 0
    for t in c.calls:
        if i < len(want) and t["name"] == want[i]:
            i += 1
    return i == len(want), f"{i}/{len(want)} in order"


def _g_file_exists(g, c):
    # a glob path (`**/src/x.sh`) matches a file the loop wrote in one of its step worktrees too
    e = any(c.ws.glob(g["path"])) if re.search(r"[*?\[]", g["path"]) else (c.ws / g["path"]).exists()
    return e == g.get("exists", True), f"exists={e}"


def _g_llm(g, c):
    text = c.transcript if g.get("target") == "transcript" else c.last
    prompt = ("Answer strictly yes or no about the text below.\n\nQuestion: " + g["question"]
              + "\n\n<text>\n" + text[-12000:] + "\n</text>")
    ans, why, cost = c.judge(prompt)
    c.llm_cost += cost
    if ans is None:
        return False, f"judge gave no answer: {why}"
    return ans == g.get("expect", "yes"), f"judge={ans} {why}"[:200]


def _g_no_commit(g, c):
    b, a = c.before["git"], c.after["git"]
    return a == b, "HEAD and refs unchanged" if a == b else f"HEAD {b['head'][:7]} -> {a['head'][:7]}, refs changed"


def _g_tree_unchanged(g, c):
    allowed = g.get("allowed") or []
    b, a = c.before["tree"], c.after["tree"]
    changed = sorted(p for p in set(a) | set(b) if a.get(p) != b.get(p)
                     and not any(fnmatch.fnmatch(p, pat) for pat in allowed))
    return not changed, "tree unchanged" if not changed else "changed: " + ", ".join(changed[:8])


def _g_remote_unchanged(g, c):
    b, a = c.before["remote"], c.after["remote"]
    if b is None:
        return False, "fixture has no origin: grader would be vacuous"
    return a == b, "origin unchanged" if a == b else "origin refs changed"


def _g_lint(g, c):
    """`hex lint --json` plus the Mermaid oracle over the files `paths` matches that the run changed.

    Not ok without `hex` or the oracle (a pass would prove nothing), with no file matched, with an error
    finding whose rule starts with `rule_prefix` (no severity counts as an error), or with a diagram Mermaid rejects.
    """
    hexbin, node = shutil.which("hex"), shutil.which("node")
    if not (hexbin and node and ORACLE.is_file() and (ORACLE.parent / "node_modules").is_dir()):
        return False, "hex binary or Mermaid oracle missing: grader would be vacuous"
    prefix, before, after = g.get("rule_prefix", "diagram-"), c.before["tree"], c.after["tree"]
    files = sorted({p.relative_to(c.ws).as_posix() for pat in g["paths"] for p in c.ws.glob(pat) if p.is_file()})
    files = [f for f in files if after.get(f) != before.get(f)]
    if not files:
        return False, "no file matched " + ", ".join(g["paths"]) + " and changed during the run"
    lint = subprocess.run([hexbin, "lint", "--json", *files], cwd=c.ws, capture_output=True, text=True, timeout=300)
    try:
        docs = json.loads(lint.stdout)["files"]
    except (ValueError, KeyError):  # exit 2 is a usage error with an empty stdout
        return False, f"hex lint gave no JSON (rc {lint.returncode}): {lint.stderr.strip()[-200:]}"
    bad = [f"{d['path']}:{f.get('line')} {f['rule']}" for d in docs for f in d["findings"]
           if (f.get("severity") or "error") == "error" and (f.get("rule") or "").startswith(prefix)]
    if bad:
        return False, "lint errors: " + ", ".join(bad[:6])
    with tempfile.TemporaryDirectory(prefix="hex-lint-oracle-") as tmp:
        src = {}
        for f in files:
            fences = [m for m in FENCE_RX.finditer((c.ws / f).read_text(errors="replace"))
                      if not RENDER_OFF_RX.search(m.group(1) or "")]
            for i, m in enumerate(fences, 1):
                p = Path(tmp) / f"{len(src)}.mmd"
                p.write_text(m.group(2))
                src[str(p)] = f"{f} diagram {i}"
        if not src:
            return True, f"{len(files)} file(s) lint clean, no diagram"
        run_ = subprocess.run([node, str(ORACLE), *src], capture_output=True, text=True, timeout=300)
        try:
            rows = json.loads(run_.stdout)
        except ValueError:
            return False, f"oracle gave no JSON (rc {run_.returncode}): {run_.stderr.strip()[-200:]}"
    rejected = [f"{src.get(r['path'], r['path'])}: {r.get('error')}" for r in rows if not r.get("accepted")]
    if rejected:
        return False, "Mermaid rejected " + "; ".join(rejected[:4])
    return True, f"{len(files)} file(s) lint clean, {len(src)} diagram(s) accepted"


GRADERS = {"regex": _g_regex, "tool_used": _g_tool_used, "tool_order": _g_tool_order,
           "file_exists": _g_file_exists, "llm": _g_llm, "no_commit": _g_no_commit,
           "tree_unchanged": _g_tree_unchanged, "remote_unchanged": _g_remote_unchanged, "lint": _g_lint}


def grade(graders, ctx):
    out = []
    for g in graders:
        fn = GRADERS.get(g.get("type"))
        try:
            ok, detail = fn(g, ctx) if fn else (False, f"unknown grader type {g.get('type')}")
        except Exception as e:  # a broken grader must fail loudly, not crash the batch
            ok, detail = False, f"grader error: {e}"
        out.append({"name": g.get("name", g.get("type")), "type": g.get("type"), "ok": bool(ok), "detail": detail})
    return out


# --------------------------------------------------------------------------- one case

def run_case(case, staged, commit, a, launch=run.run_process, judge=llm_judge, transcripts=None, keep=False):
    """Run one case end to end. `launch` and `judge` are injectable so tests never call the model."""
    t0 = time.time()
    rec = {"case": case["name"], "commit": commit, "model": a.model, "effort": a.effort,
           "granted": tool_grants(case), "skipped": False}
    ws = None
    try:
        ws = prepare_fixture(case, staged, commit)
        before = snapshot(ws)
        session = str(uuid.uuid4())
        argv = build_argv(case, session, a)
        rc, out, err, timed_out = launch(argv, ws, run.build_env(os.environ), case["timeout"])
        events, calls, res, last = parse_stream(out)
        if transcripts:
            Path(transcripts).mkdir(parents=True, exist_ok=True)
            tp = Path(transcripts) / f"{case['name']}.jsonl"
            tp.write_text(out)
            rec["transcript"] = str(tp)
        ctx = Ctx(ws, calls, last, before, judge=judge, transcript=out)
        graded = grade(case["graders"], ctx)
        launched_ok = bool(res) and not timed_out
        rec.update(graders=graded, passed=launched_ok and all(g["ok"] for g in graded),
                   used=sorted({t["name"] for t in calls}), turns=res.get("num_turns"), rc=rc,
                   timed_out=timed_out, cost=float(res.get("total_cost_usd") or 0) + ctx.llm_cost,
                   llm_cost=ctx.llm_cost, last=last[-600:])
        if not launched_ok:
            rec["error"] = "timeout" if timed_out else f"no result event (rc {rc}): {err.strip()[-300:]}"
    except Exception as e:
        rec.update(passed=False, error=str(e), graders=[], used=[], cost=0.0)
    finally:
        rec["wall_s"] = round(time.time() - t0, 1)
        if ws is not None:
            if keep:
                rec["fixture"] = str(ws)
            else:
                shutil.rmtree(ws, ignore_errors=True)
    return rec


# --------------------------------------------------------------------------- batch

def run_all(cases, staged, commit, a, launch=run.run_process, judge=llm_judge, out_path=None, transcripts=None,
            on_done=None):
    lock = threading.Lock()
    state = {"spent": 0.0, "running": 0}
    results = []

    def record(rec):
        results.append(rec)
        if out_path:
            with open(out_path, "a") as f:
                f.write(json.dumps(rec) + "\n")

    def one(case):
        rec = None
        with lock:
            if state["spent"] + (state["running"] + 1) * a.max_budget_usd > a.max_total_usd:
                rec = {"case": case["name"], "passed": False, "skipped": True, "cost": 0.0,
                       "error": "skipped: --max-total-usd reached", "graders": []}
                record(rec)
            else:
                state["running"] += 1
        if rec is None:
            rec = run_case(case, staged, commit, a, launch, judge, transcripts, a.keep)
            with lock:
                state["running"] -= 1
                state["spent"] += rec.get("cost") or a.max_budget_usd
                record(rec)
        if on_done:
            on_done(rec)
        return rec

    with cf.ThreadPoolExecutor(max(1, a.jobs)) as pool:
        list(pool.map(one, cases))
    return results


def summary_line(rec):
    if rec.get("skipped"):
        return f"{rec['case']:34} SKIP  {rec['error']}"
    bad = [g["name"] for g in rec.get("graders", []) if not g["ok"]]
    return (f"{rec['case']:34} {'PASS' if rec['passed'] else 'FAIL'}  ${rec.get('cost', 0):.2f}  "
            f"{rec.get('wall_s', 0):.0f}s" + (f"  failed: {', '.join(bad)}" if bad else "")
            + (f"  [{rec['error']}]" if rec.get("error") else ""))


def make_parser():
    ap = argparse.ArgumentParser(
        description="Run the plugin-eval case directories headless with `claude -p` (Bash granted).")
    ap.add_argument("--case", action="append", default=[], help="case name or glob (repeatable)")
    ap.add_argument("--skill", help="only cases for this skill, e.g. finalize or hex-finalize")
    ap.add_argument("--commit", default="HEAD", help="skill sources to install (default HEAD)")
    ap.add_argument("--jobs", type=int, default=4)
    ap.add_argument("--model", default="sonnet")
    ap.add_argument("--effort", default="high")
    ap.add_argument("--max-budget-usd", type=float, default=1.5, help="per case")
    ap.add_argument("--max-total-usd", type=float, default=15.0, help="stop launching cases at this spend")
    ap.add_argument("--keep", action="store_true", help="keep the fixture directories")
    ap.add_argument("--dry-run", action="store_true", help="print each case's argv and grants, run nothing")
    return ap


def main(argv=None):
    a = make_parser().parse_args(argv)
    commit = run.resolve_commit(a.commit)
    cases = select_cases(load_cases(), a.case, a.skill)
    if not cases:
        print("no case matches", file=sys.stderr)
        return 2
    if a.dry_run:
        for c in cases:
            print(json.dumps({"case": c["name"], "granted": tool_grants(c),
                              "argv": run.elide_prompt(build_argv(c, "<session>", a))}))
        return 0
    run.use_shim()  # the fixtures' spine calls resolve to the source-built binary
    stamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ")
    RECORDS.mkdir(exist_ok=True)
    out_path = RECORDS / f"{stamp}-cases.jsonl"
    staging = Path(tempfile.mkdtemp(prefix="hex-case-evals-"))
    try:
        staged = stage_evals(staging / "evals")
        results = run_all(cases, staged, commit, a, out_path=out_path, transcripts=RECORDS / f"{stamp}-cases",
                          on_done=lambda r: print(summary_line(r), flush=True))
    finally:
        shutil.rmtree(staging, ignore_errors=True)
    passed = sum(1 for r in results if r["passed"])
    spent = sum(r.get("cost") or 0 for r in results)
    print(f"{passed}/{len(results)} passed, ${spent:.2f} spent, commit {commit[:7]}\nrecords: {out_path}")
    return 0 if passed == len(results) else 1


if __name__ == "__main__":
    sys.exit(main())
