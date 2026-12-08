"""worktree: the pipeline worktrees of /hex-execute (names, graph, add, commit, merge-order, reap).

Source of truth: hex-execute SKILL.md and its phase files, hex/hex-init/assets/
templates/plan.md (Contract wave, step lines, the pipeline table). Reads plans through
plan.args() and the homes through state.homes(); never writes the skill directory and
never contacts the network. The only things written are git objects, branches and
worktrees (through git itself), one table cell of a plan (`reap`) and the plan's
`- Feature-branch:` line (`add`, once). Worktrees are
removed only through `git worktree remove`; nothing here deletes a path by itself.

Names (single source: brief.py and config.py import these)
    plan_slug(plan_path)      file stem, lower case, every run of non [a-z0-9] -> `-`, trimmed
                              `plan_eval_feature.md` -> `plan-eval-feature`
    pipeline_slug(pid)        same rule on the id: `P1` -> `p1`, `wave` -> `wave`
    feature_branch(slug)      `hex/<slug>`, the default feature branch
    resolve_feature(root,slug,text)  the plan's feature branch, one rule for every command: the
                              recorded `- Feature-branch: <name>` Status line (validated: a valid
                              branch name, no leading `-`, not the trunk, not a pipeline branch;
                              invalid -> the graph is invalid), else the main checkout's current
                              branch when it is not the trunk, detached or a pipeline branch, else
                              `hex/<slug>`; `worktree add` records the name it used
    pipeline_branch(slug,pid) `hex/<slug>--<pipeline slug>`
    worktree_path(root, pid)  `<root>/<worktrees home>/<pipeline slug>`, absolute; the home is
                              the Worktrees pointer of hex.md (default `.agents/worktrees`)
    WAVE = "wave"             the id of the contract-wave chain
    Step-done marker          a commit whose message carries the trailer `Hex-Step: <step id>`

Functions
    graph(root, plan) -> {"ok", "command": "worktree graph", "plan" (rel), "path" (abs), "slug",
                          "feature", "state", "federated", "wave": {"check": str|None}|None,
                          "chains": [{"id", "slug", "branch", "path", "steps", "depends_on",
                                      "files", "marks", "status", "scope"}], wave first, then
                                      table order,
                          "steps": {id: {"pipeline", "title", "files", "covers", "done", "line"}},
                          "critical_path", "errors" (when ok is false)}
        The contract wave is an ordinary first chain. A heading `Contract wave` (level 2-6, any
        case) opens the section, which ends at the next heading of the same or a higher level.
        Its items are `- [ ] **<label>:** ...` lines; the `- Files:` and `- Covers:` sub-bullets
        may continue on deeper-indented lines that do not start a bullet. A non-bullet line
        `Check: ...` gives the wave check (its first backticked command). With at least one
        item there is one step `wave` (title = labels joined by "; ", files and covers = unions,
        done = every item checked) in chain `wave`, which every real pipeline depends on
        (prepended to its `depends_on`). A chain's declared file set is the table row's
        Expected Files plus every own step's Files, order kept, duplicates dropped. Pipeline
        ids whose slugs are empty or collide (or equal `wave` while a wave exists) are errors.
    done_steps(root, g) -> set of step ids: the `Hex-Step:` trailer values reachable from the
        feature branch and every chain branch that exists, plus the steps whose plan checkbox is
        checked. Missing refs are tolerated.
    chain_state(root, g, done=None) -> {chain id: {"complete", "merged", "failed", "exists",
        "tip", "worktree"}}. complete = every step done or table Status merged; merged = Status
        merged, or complete and either the branch tip is an ancestor of the feature branch or
        (branch gone after reap) every step's `Hex-Step:` commit is in the feature branch. A fresh
        branch at its producers' tip is therefore not merged. failed = Status failed.
    add(root, plan, pid) -> {"ok", "command": "worktree add", "pipeline", "branch", "path",
        "base" (sha), "feature", "created", "updated", "error"?}
        Creates the feature branch at the root checkout's HEAD when missing (the main checkout
        never switches) and records it in the plan's Status block (`- Feature-branch:`, after the
        State line, atomic write) unless a line is already there. Every dependency must be complete and not failed. The base is the first of
        the dependency tips (their branch tip, else the feature tip; none -> the feature tip)
        left after dropping tips that are ancestors of another tip; the other tips are merged in
        (`--no-ff`). An existing worktree must be on the pipeline branch; tips it lacks are
        brought in only while the branch has no commits of its own (fast-forward for one tip),
        else the call refuses. A path on disk that is not a registered worktree is refused and
        never touched. Federated plans are refused. `git worktree add` is retried once.
    commit(root, worktree, msg, paths, step=None) -> {"ok", "command": "worktree commit", "sha",
        "branch", "pipeline", "files", "step", "error"?}
        The only commit path for step agents. Refuses when the worktree is not a registered
        worktree or is the primary checkout; its branch is not `hex/<slug>--<pipeline>` or no
        plan in the plans home has that slug; an armed finalize ref exists for the branch; no
        path was given; a path is absolute outside the worktree, holds `..`, or lies outside the
        pipeline's declared file set (exact match, directory prefix when the entry ends in `/`
        or `/**`, fnmatch when it has a glob character); `step` is not a step of the pipeline;
        nothing is staged. Commits only the given paths (`git commit -- PATHS`), `--no-verify`,
        with the trailer `Hex-Step: <step>` as its own paragraph when a step is given.
    merge_order(root, plan) -> {"ok", "command": "worktree merge-order", "feature", "order",
        "chains": [{"id", "branch", "exists", "complete", "merged", "failed", "own_files",
        "out_of_set", "ready"}]}
        Producers first: chains sort by dependency depth (wave first), inside a depth critical
        path first, then table order. own_files = files changed by the chain's own non-merge
        commits (`<branch> --not <feature> <dependency branches>`). ready = exists, complete,
        not merged, not failed, no out_of_set file. ok is false when a complete chain has
        out_of_set files.
    reap(root, plan=None) -> {"ok", "command": "worktree reap", "removed": [{"path", "branch"}],
        "kept": [{"path", "branch", "reason"}], "marked": [pipeline ids]}
        Looks at the registered non-primary worktrees under the worktrees home on branches
        `hex/<slug>--*` (only the plan's slug when a plan is given). merged (tip is an ancestor
        of `hex/<slug>`) and clean (`git status --porcelain` empty) -> `git worktree remove`
        (`--force` only after git refused a clean tree), then `git branch -D`; afterwards
        `git worktree prune`. Otherwise kept with reason `not merged`, `dirty: <first 5 paths>`
        or `feature branch ... missing`. With a plan, a chain whose steps are not all done is
        also kept (`incomplete: steps not done`): an unstarted worktree based on merged work
        has a tip that is already an ancestor of the feature branch. With a plan, the Status cell of each removed real
        pipeline becomes `merged` (that cell only, atomic write). ok stays true when some are kept.

CLI
    hex.py worktree add PLAN PIPELINE [--json]
    hex.py worktree commit --worktree ABS -m MSG [--step ID] [--json] -- PATHS...
    hex.py worktree merge-order PLAN [--json]
    hex.py worktree reap [PLAN] [--json]
    Exit 0 ok, 1 refused or finding, 2 usage. With --json one object with "ok" and "command".
"""

import argparse
import fnmatch
import os
import re
import subprocess
import tempfile
from pathlib import Path

from hexlib import finalize, state
from hexlib import plan as _plan

WAVE = "wave"
STEP_TRAILER = "Hex-Step"

WAVE_RE = re.compile(r"^(#{2,6})\s+Contract wave\b", re.I)
HEAD_RE = re.compile(r"^(#{1,6})\s")
ITEM_RE = re.compile(r"^(\s*)- \[([ xX])\] \*\*(.+?)\*\*\s*(.*)$")
SUB_RE = re.compile(r"^(\s+)[-*]\s+(Files|Covers):\s*(.*)$")
BULLET_RE = re.compile(r"^\s*[-*]\s")
CHECK_RE = re.compile(r"^\s*Check:\s*(.*)$", re.I)
FENCE_RE = re.compile(r"^\s*(```|~~~)")
PIPE_BRANCH_RE = re.compile(r"^hex/([a-z0-9]+(?:-[a-z0-9]+)*)--([a-z0-9]+(?:-[a-z0-9]+)*)$")
GLOB_CHARS = "*?["
FEATURE_LINE_RE = re.compile(r"^-\s+Feature-branch:\s*(.*?)\s*$")


# --- names -------------------------------------------------------------------

def _slug(text):
    return re.sub(r"[^a-z0-9]+", "-", str(text).lower()).strip("-")


def plan_slug(plan_path):
    return _slug(Path(str(plan_path)).stem)


def pipeline_slug(pid):
    return _slug(pid)


def feature_branch(slug):
    return "hex/" + slug


def pipeline_branch(slug, pid):
    return "hex/%s--%s" % (slug, pipeline_slug(pid))


def worktree_path(root, pid):
    root = Path(os.path.abspath(str(root)))
    hs = state.homes(root, state.find_memory(root))
    return str(root / hs["worktrees"]["path"] / pipeline_slug(pid))


def recorded_feature(text):
    """(name, line) of the plan's `- Feature-branch:` Status line (first 40 lines), else (None, None)."""
    for i, ln in enumerate(text.splitlines()[:40]):
        m = FEATURE_LINE_RE.match(ln)
        if m:
            return re.sub(r"<!--.*", "", m.group(1)).strip(), i + 1
    return None, None


def feature_name_error(root, name):
    """Why `name` cannot be a feature branch, or None."""
    if not name:
        return "the Feature-branch line is empty"
    if name.startswith("-"):
        return "feature branch %r starts with `-`" % name
    if _git(root, "check-ref-format", "--branch", name).returncode != 0:
        return "feature branch %r is not a valid branch name" % name
    if name in {"main", "master", finalize._trunk(root)} - {None}:
        return "feature branch %r is the trunk" % name
    if PIPE_BRANCH_RE.match(name):
        return "feature branch %r is a pipeline branch" % name
    return None


def resolve_feature(root, slug, text):
    """The plan's feature branch; every command resolves it here.

    A recorded `- Feature-branch:` line wins (validated). Else the main checkout's current
    branch when it is not the trunk, not detached and not a pipeline branch; else `hex/<slug>`.
    -> {"name", "source": "recorded" | "checkout" | "new", "line", "error"}; `worktree add`
    records an unrecorded name, so resume never depends on what is checked out later.
    """
    name, line = recorded_feature(text)
    if line is not None:
        return {"name": name, "source": "recorded", "line": line, "error": feature_name_error(root, name)}
    r = _git(root, "symbolic-ref", "--quiet", "--short", "HEAD")
    cur = r.stdout.strip() if r.returncode == 0 else ""
    if cur and feature_name_error(root, cur) is None:
        return {"name": cur, "source": "checkout", "line": None, "error": None}
    return {"name": feature_branch(slug), "source": "new", "line": None, "error": None}


def record_feature(plan_file, name):
    """Insert `- Feature-branch: <name>` after the plan's `- State:` line; never rewrites a recorded
    line. -> None or the error text."""
    text = _plan._read(Path(plan_file), exact=True)
    if recorded_feature(text)[1] is not None:
        return None
    st = state.plan_status(text)
    if st["line"] is None:
        return "no `- State:` line in the first 40 lines; feature branch not recorded"
    lines = text.splitlines(keepends=True)
    raw = lines[st["line"] - 1]
    eol = raw[len(raw.rstrip("\r\n")):] or "\n"
    lines[st["line"] - 1] = raw if raw.endswith(("\n", "\r")) else raw + eol
    lines.insert(st["line"], "- Feature-branch: %s%s" % (name, eol))
    return _plan.write_atomic(plan_file, "".join(lines))


# --- git ---------------------------------------------------------------------

def _git(cwd, *args, env=None):
    """git in cwd; never raises on a non-zero exit, never reads stdin, never opens an editor."""
    e = dict(os.environ)
    e.update({"LC_ALL": "C", "GIT_EDITOR": "true", "GIT_TERMINAL_PROMPT": "0"})
    for var in ("GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_COMMON_DIR", "GIT_OBJECT_DIRECTORY"):
        e.pop(var, None)
    if env:
        e.update(env)
    argv = ["git", "-C", str(cwd), "-c", "core.quotepath=false"] + list(args)
    try:
        return subprocess.run(argv, capture_output=True, text=True, encoding="utf-8", errors="replace",
                              env=e, stdin=subprocess.DEVNULL, timeout=300)
    except FileNotFoundError:
        return subprocess.CompletedProcess(argv, 127, "", "git not found")
    except subprocess.TimeoutExpired:
        return subprocess.CompletedProcess(argv, 124, "", "git timed out")


def _err(r):
    lines = (r.stderr or r.stdout or "").strip().splitlines()
    return lines[-1] if lines else "git failed"


def _rev(root, ref):
    r = _git(root, "rev-parse", "--verify", "--quiet", ref + "^{commit}")
    return r.stdout.strip() if r.returncode == 0 and r.stdout.strip() else None


def _head(branch):
    return "refs/heads/" + branch


def _is_anc(root, a, b):
    return _git(root, "merge-base", "--is-ancestor", a, b).returncode == 0


def _real(p):
    return os.path.realpath(str(p))


def _registered(root):
    return {_real(w["path"]): w for w in state.worktrees(root)}


def _match_files(rel, declared):
    """rel (posix, relative) lies inside one of the declared entries."""
    for d in declared:
        d = d.strip().strip("`")
        while d.startswith("./"):
            d = d[2:]
        if not d:
            continue
        base = None
        if d.endswith("/**"):
            base = d[:-3]
        elif d.endswith("/"):
            base = d[:-1]
        if base is not None:
            if rel == base or rel.startswith(base + "/"):
                return True
        elif any(c in d for c in GLOB_CHARS):
            if fnmatch.fnmatchcase(rel, d):
                return True
        elif rel == d:
            return True
    return False


def _uniq(items):
    out = []
    for x in items:
        if x not in out:
            out.append(x)
    return out


# --- graph -------------------------------------------------------------------

def _wave_items(body, first_line):
    items = []
    i = 0
    while i < len(body):
        m = ITEM_RE.match(body[i])
        if not m:
            i += 1
            continue
        ind = len(m.group(1))
        item = {"label": m.group(3).strip().rstrip(":").strip(), "done": m.group(2) in "xX", "line": first_line + i}
        buf = {"Files": [], "Covers": []}
        cur, subind = None, 0
        j = i + 1
        while j < len(body):
            ln = body[j]
            if not ln.strip():
                cur = None
            else:
                indent = len(ln) - len(ln.lstrip())
                if indent <= ind:
                    break
                sm = SUB_RE.match(ln)
                if sm:
                    cur, subind = sm.group(2), len(sm.group(1))
                    buf[cur].append(sm.group(3))
                elif BULLET_RE.match(ln):
                    cur = None
                elif cur and indent > subind:
                    buf[cur].append(ln.strip())
                else:
                    cur = None
            j += 1
        item["files"] = _plan._file_tokens(", ".join(buf["Files"]))
        item["covers"] = _plan.ID_RE.findall(" ".join(buf["Covers"]))
        items.append(item)
        i = j
    return items


def _wave_section(lines):
    """-> (items, check) of the Contract wave section, or None."""
    start = level = None
    fence = False
    for i, ln in enumerate(lines):
        if FENCE_RE.match(ln):
            fence = not fence
        elif not fence:
            m = WAVE_RE.match(ln)
            if m:
                start, level = i + 1, len(m.group(1))
                break
    if start is None:
        return None
    end, fence = len(lines), False
    for j in range(start, len(lines)):
        ln = lines[j]
        if FENCE_RE.match(ln):
            fence = not fence
        elif not fence:
            h = HEAD_RE.match(ln)
            if h and len(h.group(1)) <= level:
                end = j
                break
    body = lines[start:end]
    check = None
    for ln in body:
        cm = CHECK_RE.match(ln)
        if cm and check is None:
            ticks = re.findall(r"`([^`]+)`", cm.group(1))
            check = ticks[0].strip() if ticks else None
    return _wave_items(body, start + 1), check


def graph(root, plan):
    root = Path(os.path.abspath(str(root)))
    f = Path(os.path.abspath(str(_plan._resolve(root, plan))))
    res = {"ok": False, "command": "worktree graph", "plan": state._rel(root, f), "path": str(f)}
    a = _plan.args(root, f)
    if not a["ok"]:
        res["errors"] = a["errors"]
        return res
    slug = plan_slug(f)
    text = _plan._read(f)
    fb = resolve_feature(root, slug, text)
    if fb["error"]:
        res["errors"] = [{"check": "feature-branch", "path": res["plan"], "line": fb["line"], "message": fb["error"]}]
        return res
    sec = _wave_section(text.splitlines())
    items, check = sec if sec and sec[0] else ([], None)
    steps = {sid: {k: s[k] for k in ("pipeline", "title", "files", "covers", "done", "line")}
             for sid, s in a["steps"].items()}
    chains = []
    if items:
        files = _uniq([x for it in items for x in it["files"]])
        steps[WAVE] = {"pipeline": WAVE, "title": "; ".join(it["label"] for it in items), "files": files,
                       "covers": _uniq([x for it in items for x in it["covers"]]),
                       "done": all(it["done"] for it in items), "line": items[0]["line"]}
        chains.append({"id": WAVE, "slug": WAVE, "branch": pipeline_branch(slug, WAVE),
                       "path": worktree_path(root, WAVE), "steps": [WAVE], "depends_on": [], "files": files,
                       "marks": [], "status": "pending", "scope": "contract wave"})
    for p in a["pipelines"]:
        files = list(p["files"])
        for sid in p["steps"]:
            files += steps[sid]["files"]
        chains.append({"id": p["id"], "slug": pipeline_slug(p["id"]), "branch": pipeline_branch(slug, p["id"]),
                       "path": worktree_path(root, p["id"]), "steps": list(p["steps"]),
                       "depends_on": ([WAVE] if items else []) + list(p["depends_on"]),
                       "files": _uniq(files), "marks": list(p["marks"]), "status": p["status"],
                       "scope": p["scope"]})
    errors, seen = [], {}
    for c in chains:
        if not c["slug"]:
            errors.append({"check": "worktree-slug", "path": res["plan"], "line": None,
                           "message": "pipeline %r has an empty slug" % c["id"]})
        elif c["slug"] in seen:
            errors.append({"check": "worktree-slug", "path": res["plan"], "line": None,
                           "message": "pipelines %s and %s share the slug %s" % (seen[c["slug"]], c["id"], c["slug"])})
        seen.setdefault(c["slug"], c["id"])
    if errors:
        res["errors"] = errors
        return res
    res.update(ok=True, slug=slug, feature=fb["name"], feature_source=fb["source"], state=a["state"], federated=a["federated"],
               wave={"check": check} if items else None, chains=chains, steps=steps,
               critical_path=a["critical_path"])
    return res


# --- derived progress ----------------------------------------------------------

def done_steps(root, g):
    refs = [_head(g["feature"])] + [_head(c["branch"]) for c in g["chains"]]
    refs = [r for r in refs if _rev(root, r)]
    out = set()
    if refs:
        r = _git(root, "log", "--format=%(trailers:key=" + STEP_TRAILER + ",valueonly)", *refs)
        if r.returncode == 0:
            out.update(ln.strip() for ln in r.stdout.splitlines() if ln.strip())
    out.update(sid for sid, s in g["steps"].items() if s["done"])
    return out


def chain_state(root, g, done=None):
    done = done_steps(root, g) if done is None else done
    feature_tip = _rev(root, _head(g["feature"]))
    regs = _registered(root)
    in_feature = set()
    if feature_tip:
        r = _git(root, "log", "--format=%(trailers:key=" + STEP_TRAILER + ",valueonly)", feature_tip)
        in_feature = {ln.strip() for ln in r.stdout.splitlines() if ln.strip()} if r.returncode == 0 else set()
    out = {}
    for c in g["chains"]:
        tip = _rev(root, _head(c["branch"]))
        merged_row = c["status"] == "merged"
        complete = merged_row or all(s in done for s in c["steps"])
        # A fresh branch sits at its producers' tip, already in the feature branch: merged needs complete.
        # A reaped branch is gone: its step commits in the feature branch show the merge.
        merged = merged_row or (complete and feature_tip is not None and (
            _is_anc(root, tip, feature_tip) if tip else all(s in in_feature for s in c["steps"])))
        out[c["id"]] = {
            "complete": complete,
            "merged": merged,
            "failed": c["status"] == "failed",
            "exists": tip is not None,
            "tip": tip,
            "worktree": _real(c["path"]) in regs,
        }
    return out


# --- add ---------------------------------------------------------------------

def _worktree_add(root, *argv):
    r = _git(root, "worktree", "add", *argv)
    if r.returncode != 0:
        r = _git(root, "worktree", "add", *argv)  # concurrent adds can contend on git locks
    return r


def _reconcile(root, g, chain, wt, tips, owners):
    """Bring the dependency tips into the worktree at wt. -> (updated, error)."""
    head = _git(wt, "rev-parse", "HEAD").stdout.strip()
    missing = [t for t in tips if not _is_anc(root, t, head)]
    if not missing:
        return False, None
    names = _uniq([d for t in missing for d in owners[t]])
    own = _git(root, "log", "--no-merges", "--format=%H", _head(chain["branch"]), "--not",
               _head(g["feature"]), *tips)
    if own.stdout.strip():
        return False, "worktree has its own commits and lacks %s; reconcile by hand" % ", ".join(names)
    if len(missing) == 1 and _is_anc(root, head, missing[0]):
        r = _git(wt, "merge", "--ff-only", missing[0])
    else:
        r = _git(wt, "merge", "--no-ff", "--no-verify", "--no-edit", "-m",
                 "chore: bring %s into %s" % (", ".join(names), chain["id"]), *missing)
    if r.returncode != 0:
        conflicts = [x for x in _git(wt, "diff", "--name-only", "--diff-filter=U").stdout.splitlines() if x]
        _git(wt, "merge", "--abort")
        return False, "merge of %s into %s failed%s" % (", ".join(names), chain["id"],
                                                         ": conflicts in " + ", ".join(conflicts) if conflicts else ": " + _err(r))
    return True, None


def add(root, plan, pid):
    root = Path(os.path.abspath(str(root)))
    res = {"ok": False, "command": "worktree add", "pipeline": pid, "branch": None, "path": None,
           "base": None, "feature": None, "created": False, "updated": False}
    g = graph(root, plan)
    if not g["ok"]:
        res["error"] = "plan graph is invalid: " + "; ".join(e["message"] for e in g["errors"])
        return res
    chain = next((c for c in g["chains"] if c["id"] == pid), None)
    if chain is None:
        res["error"] = "unknown pipeline %r; pipelines: %s" % (pid, ", ".join(c["id"] for c in g["chains"]))
        return res
    feature = g["feature"]
    res.update(branch=chain["branch"], path=chain["path"], feature=feature)
    if g["federated"]:
        res["error"] = "federated plans run on the degraded path; see hex-execute/federation.md"
        return res
    states = chain_state(root, g)
    for d in chain["depends_on"]:
        if not states[d]["complete"] or states[d]["failed"]:
            res["error"] = "dependency %s is not complete" % d + (" (failed)" if states[d]["failed"] else "")
            return res
    if not _rev(root, _head(feature)):
        r = _git(root, "branch", feature, "HEAD")
        if r.returncode != 0:
            res["error"] = "cannot create %s at HEAD: %s" % (feature, _err(r))
            return res
    if g["feature_source"] != "recorded":
        err = record_feature(g["path"], feature)
        if err:
            res["error"] = err
            return res
    feature_tip = _rev(root, _head(feature))
    owners = {}
    for d in chain["depends_on"] or [None]:
        tip = states[d]["tip"] if d and states[d]["exists"] else feature_tip
        owners.setdefault(tip, []).append(d or feature)
    tips = list(owners)
    tips = [t for t in tips if not any(o != t and _is_anc(root, t, o) for o in tips)]
    base = tips[0]
    res["base"] = base
    path = chain["path"]
    entry = _registered(root).get(_real(path))
    if entry and entry["prunable"]:
        _git(root, "worktree", "prune")
        entry = None
    if entry:
        if entry["branch"] != chain["branch"]:
            res["error"] = "worktree %s is on branch %s, expected %s" % (path, entry["branch"], chain["branch"])
            return res
    else:
        if os.path.lexists(path):
            res["error"] = "%s exists and is not a registered worktree; it is left untouched" % path
            return res
        if _rev(root, _head(chain["branch"])):
            r = _worktree_add(root, path, chain["branch"])
        else:
            r = _worktree_add(root, "-b", chain["branch"], path, base)
        if r.returncode != 0:
            res["error"] = "git worktree add failed: " + _err(r)
            return res
        res["created"] = True
    updated, error = _reconcile(root, g, chain, path, tips, owners)
    if error:
        res["error"] = error
        return res
    res.update(ok=True, updated=updated)
    return res


# --- commit ------------------------------------------------------------------

def _within(wt, p):
    """-> (relative posix path, None) or (None, reason)."""
    if "\x00" in p or not p.strip():
        return None, "empty or invalid path"
    n = os.path.normpath(p)
    if os.path.isabs(n):
        for base in _uniq([os.path.normpath(wt), _real(wt)]):
            if n == base or n.startswith(base + os.sep):
                return os.path.relpath(n, base).replace(os.sep, "/"), None
        return None, "path %s is absolute and outside the worktree" % p
    if n == ".." or n.startswith(".." + os.sep):
        return None, "path %s contains `..` after normalisation" % p
    return n.replace(os.sep, "/"), None


def commit(root, wt, msg, paths, step=None):
    root = Path(os.path.abspath(str(root)))
    res = {"ok": False, "command": "worktree commit", "sha": None, "branch": None, "pipeline": None,
           "files": [], "step": step}

    def refuse(text):
        res["error"] = text
        return res

    entry = _registered(root).get(_real(wt))
    if entry is None:
        return refuse("%s is not a registered worktree of this repository" % wt)
    if entry["primary"]:
        return refuse("%s is the primary checkout; step agents commit only in their pipeline worktree" % wt)
    branch = entry["branch"]
    res["branch"] = branch
    m = PIPE_BRANCH_RE.match(branch or "")
    if not m:
        return refuse("branch %s is not of the form hex/<slug>--<pipeline>" % branch)
    hs = state.homes(root, state.find_memory(root))
    plans_home = root / hs["plans"]["path"]
    plan_file = next((p for p in sorted(plans_home.glob("*.md")) if plan_slug(p) == m.group(1)), None) \
        if plans_home.is_dir() else None
    if plan_file is None:
        return refuse("no plan in %s has the slug %s" % (hs["plans"]["path"], m.group(1)))
    if _rev(root, finalize.armed_ref(branch)):
        return refuse("an armed finalize ref exists for %s; a finalize is in flight" % branch)
    g = graph(root, plan_file)
    if not g["ok"]:
        return refuse("plan graph is invalid: " + "; ".join(e["message"] for e in g["errors"]))
    chain = next((c for c in g["chains"] if c["slug"] == m.group(2)), None)
    if chain is None:
        return refuse("plan %s has no pipeline with the slug %s" % (g["plan"], m.group(2)))
    res["pipeline"] = chain["id"]
    if not paths:
        return refuse("no path given; name the files to commit after `--`")
    rels = []
    for p in paths:
        rel, why = _within(wt, p)
        if why:
            return refuse(why)
        if not _match_files(rel, chain["files"]):
            return refuse("path %s is outside the declared file set of %s" % (p, chain["id"]))
        rels.append(rel)
    if re.search(r"(?im)^\s*hex-step\s*:", msg or ""):
        return refuse("the message carries a %s: line; only --step writes that trailer" % STEP_TRAILER)
    if step is not None and step not in chain["steps"]:
        return refuse("step %s is not in pipeline %s (steps: %s)" % (step, chain["id"], ", ".join(chain["steps"])))
    r = _git(wt, "add", "--", *rels)
    if r.returncode != 0:
        return refuse("git add failed: " + _err(r))
    if _git(wt, "diff", "--cached", "--quiet", "--", *rels).returncode == 0:
        return refuse("nothing to commit in %s" % ", ".join(rels))
    msgs = ["-m", msg] + (["-m", "%s: %s" % (STEP_TRAILER, step)] if step else [])
    r = _git(wt, "commit", "--no-verify", *(msgs + ["--"] + rels))
    if r.returncode != 0:
        return refuse("git commit failed: " + _err(r))
    res["sha"] = _git(wt, "rev-parse", "HEAD").stdout.strip()
    res["files"] = [x for x in _git(wt, "diff-tree", "--no-commit-id", "--name-only", "-r", "HEAD").stdout.splitlines() if x]
    res["ok"] = True
    return res


# --- merge-order ---------------------------------------------------------------

def _order(g):
    chains = g["chains"]
    by = {c["id"]: c for c in chains}
    depth = {}

    def level(cid):
        if cid not in depth:
            depth[cid] = 1 + max([level(d) for d in by[cid]["depends_on"] if d in by] or [-1])
        return depth[cid]

    crit = g["critical_path"]
    pos = {c["id"]: i for i, c in enumerate(chains)}
    return sorted((c["id"] for c in chains),
                  key=lambda i: (level(i), i not in crit, crit.index(i) if i in crit else 0, pos[i]))


def merge_order(root, plan):
    root = Path(os.path.abspath(str(root)))
    res = {"ok": False, "command": "worktree merge-order", "feature": None, "order": [], "chains": []}
    g = graph(root, plan)
    if not g["ok"]:
        res["errors"] = g["errors"]
        return res
    res["feature"] = g["feature"]
    states = chain_state(root, g)
    by = {c["id"]: c for c in g["chains"]}
    feature_exists = bool(_rev(root, _head(g["feature"])))
    out, ok = {}, True
    for cid in _order(g):
        c, s = by[cid], states[cid]
        own = []
        if s["exists"]:
            refs = [_head(c["branch"]), "--not"]
            if feature_exists:
                refs.append(_head(g["feature"]))
            refs += [_head(by[d]["branch"]) for d in c["depends_on"] if states[d]["exists"]]
            r = _git(root, "log", "--no-merges", "--name-only", "--format=", *refs)
            own = _uniq([x for x in r.stdout.splitlines() if x]) if r.returncode == 0 else []
        stray = [x for x in own if not _match_files(x, c["files"])]
        ready = s["exists"] and s["complete"] and not s["merged"] and not s["failed"] and not stray
        if s["complete"] and stray:
            ok = False
        out[cid] = {"id": cid, "branch": c["branch"], "exists": s["exists"], "complete": s["complete"],
                    "merged": s["merged"], "failed": s["failed"], "own_files": own, "out_of_set": stray,
                    "ready": ready}
    res.update(ok=ok, order=list(out), chains=list(out.values()))
    return res


# --- reap --------------------------------------------------------------------

def _mark_merged(plan_file, pids):
    """Set the Status cell of the given pipeline rows to `merged`. -> ids changed."""
    f = Path(os.path.realpath(str(plan_file)))
    with open(str(f), encoding="utf-8", errors="surrogateescape", newline="") as fh:
        text = fh.read()
    table = state.pipeline_table(text)
    if not table or "Status" not in table["columns"]:
        return []
    k = table["columns"].index("Status")
    lines = text.splitlines(keepends=True)
    changed = []
    for row in table["rows"]:
        pid = _plan._clean(row.get("Pipeline"))
        if pid not in pids or _plan._clean(row.get("Status")).lower() == "merged":
            continue
        raw = lines[row["_line"] - 1]
        body = raw.rstrip("\r\n")
        eol = raw[len(body):]
        pipes = [i for i, ch in enumerate(body) if ch == "|" and (i == 0 or body[i - 1] != "\\")]
        if not body.lstrip().startswith("|") or len(pipes) <= k:
            continue
        start = pipes[k] + 1
        end = pipes[k + 1] if len(pipes) > k + 1 else len(body)
        old = body[start:end]
        new = " merged " if not old.strip() else old[:len(old) - len(old.lstrip())] + "merged" + old[len(old.rstrip()):]
        lines[row["_line"] - 1] = body[:start] + new + body[end:] + eol
        changed.append(pid)
    if changed:
        tmp = f.with_name("." + f.name + ".tmp")
        try:
            with open(str(tmp), "w", encoding="utf-8", errors="surrogateescape", newline="") as out:
                out.write("".join(lines))
            os.replace(str(tmp), str(f))
        except OSError:
            if tmp.exists():
                tmp.unlink()
            return []
    return changed


def _feature_for_slug(root, slug):
    """reap without a plan: the recorded feature branch of the plan with this slug, else `hex/<slug>`."""
    hs = state.homes(root, state.find_memory(root))
    home = root / hs["plans"]["path"]
    for p in sorted(home.glob("*.md")) if home.is_dir() else []:
        if plan_slug(p) == slug:
            name, line = recorded_feature(_plan._read(p))
            if line is not None and not feature_name_error(root, name):
                return name
    return feature_branch(slug)


def reap(root, plan=None):
    root = Path(os.path.abspath(str(root)))
    res = {"ok": True, "command": "worktree reap", "removed": [], "kept": [], "marked": []}
    g, only = None, None
    if plan is not None:
        g = graph(root, plan)
        if not g["ok"]:
            res.update(ok=False, errors=g["errors"])
            return res
        only = g["slug"]
    hs = state.homes(root, state.find_memory(root))
    home = _real(root / hs["worktrees"]["path"])
    removed_branches = []
    chain_of, complete = {}, {}
    if g is not None:
        chain_of = {c["branch"]: c["id"] for c in g["chains"]}
        complete = {cid: v["complete"] for cid, v in chain_state(root, g).items()}
    for w in state.worktrees(root):
        if w["primary"] or not w["branch"]:
            continue
        m = PIPE_BRANCH_RE.match(w["branch"])
        real = _real(w["path"])
        if not m or not real.startswith(home + os.sep) or (only and m.group(1) != only):
            continue
        item = {"path": w["path"], "branch": w["branch"]}
        feature = g["feature"] if g is not None else _feature_for_slug(root, m.group(1))
        tip = _rev(root, _head(w["branch"]))
        if not _rev(root, _head(feature)):
            res["kept"].append(dict(item, reason="feature branch %s missing" % feature))
            continue
        if not tip or not _is_anc(root, tip, _rev(root, _head(feature))):
            res["kept"].append(dict(item, reason="not merged"))
            continue
        if chain_of.get(w["branch"]) and not complete[chain_of[w["branch"]]]:
            # a fresh worktree based on merged work has a tip that is already an ancestor
            res["kept"].append(dict(item, reason="incomplete: steps not done"))
            continue
        if w["prunable"] or not os.path.isdir(w["path"]):
            res["kept"].append(dict(item, reason="worktree directory is missing; pruned, branch kept"))
            continue
        st = _git(w["path"], "status", "--porcelain")
        if st.returncode != 0:
            res["kept"].append(dict(item, reason="git status failed: " + _err(st)))
            continue
        dirty = [ln[3:] for ln in st.stdout.splitlines() if ln.strip()]
        if dirty:
            res["kept"].append(dict(item, reason="dirty: " + ", ".join(dirty[:5])))
            continue
        r = _git(root, "worktree", "remove", w["path"])
        if r.returncode != 0:
            r = _git(root, "worktree", "remove", "--force", w["path"])  # git refuses a clean tree holding a submodule
        if r.returncode != 0:
            res["kept"].append(dict(item, reason="git worktree remove failed: " + _err(r)))
            continue
        _git(root, "branch", "-D", w["branch"])  # merged was just verified
        res["removed"].append(item)
        removed_branches.append(w["branch"])
    _git(root, "worktree", "prune")
    if g is not None:
        rows = [c["id"] for c in g["chains"] if c["id"] != WAVE and c["branch"] in removed_branches]
        if rows:
            res["marked"] = _mark_merged(g["path"], rows)
    return res


# --- CLI ---------------------------------------------------------------------

def _lines(res):
    cmd = res["command"]
    if not res["ok"]:
        if cmd == "worktree merge-order" and res.get("chains"):
            pass
        else:
            return ["%s: refused: %s" % (cmd, res.get("error") or "; ".join(e["message"] for e in res.get("errors", [])))]
    if cmd == "worktree add":
        what = "created" if res["created"] else ("updated" if res["updated"] else "unchanged")
        return ["worktree add: %s %s on %s from %s (%s)" % (res["pipeline"], what, res["branch"], res["base"][:10], res["path"])]
    if cmd == "worktree commit":
        return ["worktree commit: %s on %s%s: %s" % (res["sha"][:10], res["branch"],
                                                      " (" + res["step"] + ")" if res["step"] else "", ", ".join(res["files"]))]
    if cmd == "worktree merge-order":
        out, ready = [], []
        for c in res["chains"]:
            if c["failed"]:
                word = "failed"
            elif c["merged"] and c["complete"]:
                word = "merged"
            elif not c["exists"]:
                word = "missing"
            elif not c["complete"]:
                word = "incomplete"
            elif c["ready"]:
                word = "ready"
                ready.append(c["branch"])
            else:
                word = "blocked"
            out.append("%s %s %s%s" % (c["id"], c["branch"], word,
                                       " out of set: " + ", ".join(c["out_of_set"]) if c["out_of_set"] else ""))
        if ready:
            out.append("on %s, in order:" % res["feature"])
            out += ["git merge --no-ff --no-verify " + b for b in ready]
        return out
    out = ["removed %s (%s)" % (x["path"], x["branch"]) for x in res["removed"]]
    out += ["kept %s (%s): %s" % (x["path"], x["branch"], x["reason"]) for x in res["kept"]]
    out.append("marked merged: " + (", ".join(res["marked"]) or "(none)"))
    return out


def cli(a, root):
    if a.wt_cmd == "add":
        res = add(root, a.plan, a.pipeline)
    elif a.wt_cmd == "commit":
        res = commit(root, a.worktree, a.message, list(a.paths), a.step)
    elif a.wt_cmd == "merge-order":
        res = merge_order(root, a.plan)
    else:
        res = reap(root, a.plan)
    return res, _lines(res), 0 if res["ok"] else 1


def register(sub):
    p = sub.add_parser("worktree", help="pipeline worktrees: add, commit, merge-order, reap")
    ws = p.add_subparsers(dest="wt_cmd", required=True)
    ap = ws.add_parser("add", help="create or update the worktree of one pipeline")
    ap.add_argument("plan")
    ap.add_argument("pipeline")
    cp = ws.add_parser("commit", help="commit only the given paths in a pipeline worktree")
    cp.add_argument("--worktree", required=True)
    cp.add_argument("-m", "--message", required=True)
    cp.add_argument("--step")
    cp.add_argument("paths", nargs="*")
    mp = ws.add_parser("merge-order", help="the order and readiness of the pipeline merges")
    mp.add_argument("plan")
    rp = ws.add_parser("reap", help="remove merged, clean pipeline worktrees")
    rp.add_argument("plan", nargs="?")
    for x in (ap, cp, mp, rp):
        x.add_argument("--json", action="store_true")
        x.set_defaults(func=cli)


# --- selftest ----------------------------------------------------------------

_SELFTEST_PLAN = """# Plan: Self

## Status

- State:   executing

| Pipeline | Scope | Expected Files | Wave | Depends on | Marks | Status |
|---|---|---|---|---|---|---|
| P1 | one | `a/` | 1 | — | | pending |

**Critical path:** P1

### Contract wave

- [ ] **Stubs:** stubs
  - Files: `a/stub.py`,
    `a/api.py`

Check: `true`

### Pipeline steps

- [ ] **Step P1.1:** first
  - Files: `a/one.py`
"""


def selftest():
    failures = []
    if plan_slug("plan_eval_feature.md") != "plan-eval-feature" or pipeline_slug("P1") != "p1":
        failures.append("worktree: slug rules")
    env = {"GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_NOSYSTEM": "1", "GIT_AUTHOR_NAME": "t",
           "GIT_AUTHOR_EMAIL": "t@example.com", "GIT_COMMITTER_NAME": "t", "GIT_COMMITTER_EMAIL": "t@example.com"}
    saved = {k: os.environ.get(k) for k in env}
    os.environ.update(env)
    try:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "r"
            (root / ".agents" / "plans").mkdir(parents=True)
            (root / ".agents" / "memory").mkdir(parents=True)
            (root / ".agents" / "memory" / "hex.md").write_text("## Pointers\n\n- Worktrees: `.agents/worktrees/`\n",
                                                                  encoding="utf-8")
            (root / ".agents" / "plans" / "plan_self.md").write_text(_SELFTEST_PLAN, encoding="utf-8")
            _git(root, "init", "-q")
            _git(root, "symbolic-ref", "HEAD", "refs/heads/main")
            _git(root, "add", "-A")
            _git(root, "commit", "-q", "--no-verify", "-m", "init")
            rel = ".agents/plans/plan_self.md"
            g = graph(root, rel)
            if not g["ok"] or [c["id"] for c in g["chains"]] != ["wave", "P1"] or g["wave"] != {"check": "true"} \
                    or g["chains"][0]["files"] != ["a/stub.py", "a/api.py"]:
                failures.append("worktree: graph builds the wave chain")
                return failures
            if add(root, rel, "P1")["ok"]:
                failures.append("worktree: add refuses a pipeline whose wave is incomplete")
            w = add(root, rel, "wave")
            if not w["ok"] or not w["created"] or add(root, rel, "wave")["created"]:
                failures.append("worktree: add creates the wave worktree once")
                return failures
            if commit(root, str(root), "m", ["a/stub.py"])["ok"]:
                failures.append("worktree: commit refuses the primary checkout")
            if commit(root, w["path"], "m", ["z.txt"])["ok"] or commit(root, w["path"], "m", ["../x"])["ok"]:
                failures.append("worktree: commit refuses out-of-set and `..` paths")
            (Path(w["path"]) / "a").mkdir()
            (Path(w["path"]) / "a" / "stub.py").write_text("x\n", encoding="utf-8")
            (Path(w["path"]) / "a" / "api.py").write_text("x\n", encoding="utf-8")
            c = commit(root, w["path"], "feat: stubs", ["a/stub.py", "a/api.py"], WAVE)
            if not c["ok"] or WAVE not in done_steps(root, graph(root, rel)):
                failures.append("worktree: commit writes the Hex-Step trailer")
                return failures
            if not add(root, rel, "P1")["ok"]:
                failures.append("worktree: add P1 after the wave commit")
            m = merge_order(root, rel)
            if m["order"] != ["wave", "P1"] or not m["chains"][0]["ready"]:
                failures.append("worktree: merge-order lists the wave first and ready")
            _git(root, "update-ref", "refs/heads/hex/plan-self", c["sha"])
            r = reap(root, rel)
            if [x["branch"] for x in r["removed"]] != ["hex/plan-self--wave"]:
                failures.append("worktree: reap removes the merged wave worktree only")
    finally:
        for k, v in saved.items():
            if v is None:
                os.environ.pop(k, None)
            else:
                os.environ[k] = v
    return failures
