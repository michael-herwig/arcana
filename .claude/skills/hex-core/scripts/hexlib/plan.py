"""plan: lint, transition and graph a hex plan (adr_0025 decision 7).

Sources of truth: hex/hex-init/assets/templates/plan.md (Status block, the
pipeline table, step lines), hex/DESIGN.md "Plan" bullets, hex-review
SKILL.md "The review report" (who writes which State), hex-execute SKILL.md.
Reads tables through state.pipeline_table() and state.plan_status(). Parsing
is tolerant: a legacy plan (other first column, extra columns, free-text
cells) yields findings, never an exception.

Vocabulary
    STATES      = kb.PLAN_STATES: planning plan-approved executing review landing done
    STATUSES    = pending active merged failed          (pipeline Status column)
    MARKS       = "" hard review                         (Marks column, comma separated)
    COLUMNS     = Pipeline Repo Scope "Expected Files" Wave "Depends on" Marks Status
                  Repo only when federated; legacy extra columns are read and ignored.
                  A table is a pipeline table only when its first header is `Pipeline`
                  (state.pipeline_table); legacy `WP` tables are not graphed.
    REQUIRED    = Pipeline, Expected Files, Depends on, Status (missing -> error);
                  Scope, Wave, Marks missing -> warning.

Legal State moves (TRANSITIONS, from -> set of to):
    planning      -> plan-approved
    plan-approved -> executing
    executing     -> review
    review        -> executing            (Needs Work / Request Changes)
    review        -> done                 (only when the table has no Repo column)
    review        -> landing              (only when the table has a Repo column)
    landing       -> done
    X -> X is a no-op: ok, changed false, nothing written.
    No `superseded` state: neither ADR 0025 nor the plan calls for one (open point).

Functions
    lint(root, paths=None) -> {"ok", "command": "plan lint", "errors": [...], "warnings": [...],
                               "counts": {"plans": n, "pipelines": n}}
        paths None = every *.md in the plans home that has a pipeline table or a
        State line. Findings use kb's item shape {check, path, line, message}.
        Checks (check ids):
          plan-state          State missing (in a file with a table) or not in STATES;
                              also a named plan file that does not exist
          plan-columns        a REQUIRED column missing (error) / Scope, Wave, Marks (warning)
          plan-status         a row Status not in STATUSES (an empty cell counts)
          plan-marks          a Marks value not in MARKS
          plan-repo           a Repo column in a plan not yet executing while hex.md declares no
                              `Federation:` repository (a single-repo plan has no Repo column)
          plan-disjoint       two pipelines share a (Repo, path); a path also overlaps when
                              one is a directory prefix of the other (`a/` or `a/**` vs `a/b`).
                              Repo empty or `.` is the lead `.`. One finding per pipeline pair.
          plan-deps           a Depends on entry names no pipeline (`—`, `-`, empty, `none`
                              = none); also a duplicate pipeline id
          plan-cycle          a dependency cycle; message carries the full path P1 -> P2 -> P1
                              (each pipeline depends on the next)
          plan-critical-path  no `**Critical path:**` line while the table has >= 2 pipelines
          plan-wave           (warning) declared Wave differs from the computed wave
                              (wave = 1 + max wave of dependencies, 1 without any); skipped
                              when the graph has a cycle or the cell is not a number
        Expected Files cell: backticked tokens are the paths; without backticks, split
        on `,` and `<br>`.
    transition(root, path, to) -> {"ok", "command": "plan transition", "plan", "from", "to",
                                   "changed": bool, "legal": [allowed targets from the State
                                   the plan is in after the call]}
        Rewrites only the State value on its line, keeping the padding and any
        trailing `<!-- -->` comment. Atomic: write `.<name>.tmp` beside the file,
        then os.replace onto the real path (a symlinked plan keeps its link). Illegal move, unknown state, or no State line -> ok false,
        nothing written, "error" message names the legal moves. Exit 1.
        `legal` already reflects the Repo column (landing vs done out of review).
    commit(root, path=None) -> {"ok", "command": "plan commit", "plan", "branch", "committed": [paths],
                                "skipped": [{"path", "reason"}], "sha": new HEAD or null}
        The hand-off commit of a finished run: the plan file and `hex.md` (the resolved memory file),
        each only when git already tracks it and it is modified, in one `git commit --no-verify` limited
        to exactly those paths (other staged or dirty paths stay as they are). A tracked plan carries the
        human's ask to commit it; an untracked plan or hex.md is skipped ("untracked") and stays so.
        Refuses (ok false, nothing committed, exit 1): not a git repository, a detached HEAD, the trunk
        as the checked-out branch, an armed `backup/<branch>-pre-finalize` ref, a PATH that is not a
        plan (no `- State:` line) or missing. PATH omitted: hex.md alone.
    review_write(root, path, verdict, head, fix_round, stranded=()) -> {"plan", "from", "to", "wrote": [..],
                                                                        "note"}
        What `review verdict --plan` writes. Only from State executing (first moved to review) or review;
        any other State writes nothing and says so in "note". Approve: a non-empty `stranded` keeps State
        review; else `done` (`landing` with a Repo column), `Next:` none (for landing, the re-entry
        command) and `Reviewed: <head>`. Needs Work or Request Changes: `executing`, `Next:
        /hex-execute <plan>`, and `Reviewed: <head>` unless fix_round. Nothing is committed.
    args(root, path) -> {"ok", "command": "plan args", "plan", "state", "federated",
                         "pipelines": [{"id", "repo", "scope", "files": [...], "depends_on": [...],
                                        "marks": [...], "status", "wave", "steps": [step ids]}],
                         "steps": {step id: {"pipeline", "title", "files": [...], "covers": [...],
                                             "done": bool, "line"}},
                         "chains": [[step ids of P1 in order], [P2...], ...],   # serial inside
                         "edges": [[dependency id, dependent id], ...],          # parallel across
                         "waves": [[ids of wave 1], [wave 2], ...],
                         "critical_path": [ids from the **Critical path:** line, `→`/`->` split],
                         "ready": [pending pipelines whose dependencies are all merged]}
        Steps come from `- [ ] **Step P1.2:** title` / `- [x] ...` lines with their
        indented `- Files:` and `- Covers:` sub-bullets; a step belongs to the
        pipeline whose id is the step id or its prefix before a `.`. A pipeline
        with no step lines gets one synthetic step "<id>" (done when merged) so
        every chain is non-empty. A plan with no pipeline table, or one that
        fails plan-cycle or plan-deps, returns ok false (exit 1) with "errors".
        A relative PLAN path is tried against the root first, then the cwd.

CLI
    hex.py plan lint [PLAN ...] [--json]            exit 1 on any error finding
    hex.py plan transition PLAN STATE [--json]      exit 1 when refused
    hex.py plan commit [PLAN] [--json]              exit 1 when refused
    hex.py plan args PLAN [--json]                  exit 1 when the graph is invalid
"""

import os
import re
import shutil
from pathlib import Path

from hexlib import kb, state

STATES = kb.PLAN_STATES
STATUSES = ("pending", "active", "merged", "failed")
MARKS = ("", "hard", "review")
TRANSITIONS = {
    "planning": {"plan-approved"},
    "plan-approved": {"executing"},
    "executing": {"review"},
    "review": {"executing", "done", "landing"},
    "landing": {"done"},
    "done": set(),
}
REQUIRED = ("Pipeline", "Expected Files", "Depends on", "Status")
OPTIONAL = ("Scope", "Wave", "Marks")

NONE_TOKENS = ("", "—", "–", "-", "none")
CRIT_RE = re.compile(r"^\s*(?:[-*]\s+)?\*\*Critical path\b[^*\n]*\*\*:?\s*(.*)$", re.I)
STEP_RE = re.compile(r"^(\s*)- \[([ xX])\] \*\*Step ([^*:\s]+):?\*\*:?\s*(.*)$")
SUB_RE = re.compile(r"^\s+[-*]\s+(Files|Covers):\s*(.*)$")
ID_RE = re.compile(r"\b[A-Z]+-\d+\b")
STATE_LINE_RE = re.compile(r"^(-\s+State:\s*)([^\s<]+)(.*)$", re.S)


# --- reading -----------------------------------------------------------------

def _resolve(root, path):
    p = Path(path)
    if p.is_absolute():
        return p
    for cand in (Path(root) / p, Path.cwd() / p):
        if cand.is_file():
            return cand
    return Path(root) / p


def _read(path, exact=False):
    # exact: byte-faithful round trip (transition); otherwise lossy but safe.
    with open(str(path), encoding="utf-8", errors="surrogateescape" if exact else "replace",
              newline="") as f:
        return f.read()


def _clean(cell):
    return re.sub(r"[`*]", "", cell or "").strip()


def _split_list(cell):
    out = []
    cell = re.sub(r"\([^)]*\)", " ", cell or "")  # `P1 (contract)` names P1
    for tok in re.split(r"[,;]|<br\s*/?>|\band\b|\+", cell):
        tok = _clean(tok).strip("[]() ")
        if tok.lower() not in NONE_TOKENS:
            out.append(tok)
    return out


def _file_tokens(cell):
    ticks = re.findall(r"`([^`]+)`", cell or "")
    toks = ticks if ticks else [t for t in re.split(r",|<br\s*/?>", cell or "")]
    return [t.strip() for t in toks if t.strip() and t.strip() not in ("—", "–", "-")]


def _norm_path(p):
    p = p.strip().strip("`")
    while p.startswith("./"):
        p = p[2:]
    for suffix in ("/**", "/*"):
        if p.endswith(suffix):
            p = p[:-len(suffix)]
    return p.rstrip("/") or "."


def _overlap(a, b):
    return a == b or a == "." or b == "." or a.startswith(b + "/") or b.startswith(a + "/")


def _int(cell):
    m = re.search(r"\d+", cell or "")
    return int(m.group(0)) if m else None


# --- analysis ----------------------------------------------------------------

class _Plan:
    """One parsed plan file; every check reads from here."""

    def __init__(self, root, path):
        self.root = root
        self.path = Path(path)
        self.rel = state._rel(root, self.path)
        self.text = _read(self.path)
        self.lines = self.text.splitlines()
        self.status = state.plan_status(self.text)
        self.table = state.pipeline_table(self.text)
        self.columns = self.table["columns"] if self.table else []
        self.federated = "Repo" in self.columns
        self.findings = []  # (level, check, line, message)
        self._waves = {}
        self.rows = []
        self.by_id = {}
        self._rows()
        self._checks()

    def add(self, level, check, line, message):
        self.findings.append((level, check, line, message))

    def _rows(self):
        if not self.table:
            return
        for r in self.table["rows"]:
            pid = _clean(r.get("Pipeline"))
            # decompose.md: dotted sub-rows (P1.1) are read and ignored.
            if not pid or re.fullmatch(r".+\.\d+", pid):
                continue
            repo = _clean(r.get("Repo")) or "."
            row = {
                "id": pid, "repo": repo, "scope": (r.get("Scope") or "").strip(),
                "files": _file_tokens(r.get("Expected Files")),
                "depends_on": _split_list(r.get("Depends on")),
                "marks": [m for m in (_clean(x).lower() for x in re.split(r"[,/]", r.get("Marks") or "")) if m],
                "status": _clean(r.get("Status")).lower(), "declared": r.get("Wave"),
                "line": r["_line"],
            }
            if pid in self.by_id:
                self.add("error", "plan-deps", row["line"], "duplicate pipeline id %s" % pid)
                continue
            self.by_id[pid] = row
            self.rows.append(row)

    def _checks(self):
        st = self.status
        if st["line"] is not None and st["state"] not in STATES:
            self.add("error", "plan-state", st["line"], "State %r is not one of %s"
                     % (st["state"], ", ".join(STATES)))
        if self.table:
            fed = "Repo" in self.columns
            if st["state"] == "landing" and not fed:
                self.add("error", "plan-state", st["line"], "State landing needs a Repo column (federated plans only)")
            if fed and st["state"] in ("planning", "plan-approved") and not state.homes(
                    self.root, state.find_memory(self.root))["federation"]:
                self.add("error", "plan-repo", self.table["line"] if "line" in self.table else None,
                         "a Repo column marks a federated plan, but hex.md declares no `Federation:` repository: "
                         "drop the column, or declare the repositories")
            if st["line"] is None:
                self.add("error", "plan-state", None, "no `- State:` line in the first 40 lines")
            for col in REQUIRED:
                if col not in self.columns:
                    self.add("error", "plan-columns", self.table["line"], "missing column %r" % col)
            for col in OPTIONAL:
                if col not in self.columns:
                    self.add("warning", "plan-columns", self.table["line"], "missing column %r" % col)
            self._rowchecks()
            self._graphchecks()
            if len(self.rows) >= 2 and not any(CRIT_RE.match(ln) for ln in self.lines):
                self.add("error", "plan-critical-path", self.table["line"],
                         "no `**Critical path:**` line for %d pipelines" % len(self.rows))

    def _rowchecks(self):
        for r in self.rows:
            if "Status" in self.columns and r["status"] not in STATUSES:
                self.add("error", "plan-status", r["line"], "pipeline %s: Status %r is not one of %s"
                         % (r["id"], r["status"], ", ".join(STATUSES)))
            for m in r["marks"]:
                if m not in MARKS:
                    self.add("error", "plan-marks", r["line"], "pipeline %s: Mark %r is not one of hard, review"
                             % (r["id"], m))
        hard = [r["id"] for r in self.rows if "hard" in r["marks"]]
        if len(hard) > max(1, len(self.rows) // 4):
            self.add("warning", "plan-marks", None, "%d pipelines marked hard (%s); at most one in four"
                     % (len(hard), ", ".join(hard)))
        for i, a in enumerate(self.rows):
            for b in self.rows[i + 1:]:
                if a["repo"] != b["repo"]:
                    continue
                hits = []
                for fa in a["files"]:
                    for fb in b["files"]:
                        if _overlap(_norm_path(fa), _norm_path(fb)):
                            hits.append("%s ~ %s" % (fa, fb) if fa != fb else fa)
                if hits:
                    self.add("error", "plan-disjoint", b["line"],
                             "pipelines %s and %s overlap in repo %s: %s"
                             % (a["id"], b["id"], a["repo"], ", ".join(hits[:3]) + (" ..." if len(hits) > 3 else "")))

    def _graphchecks(self):
        for r in self.rows:
            for d in r["depends_on"]:
                if d not in self.by_id:
                    self.add("error", "plan-deps", r["line"], "pipeline %s depends on unknown %r" % (r["id"], d))
        self.cycles = self._cycles()
        for cyc in self.cycles:
            self.add("error", "plan-cycle", self.by_id[cyc[0]]["line"],
                     "dependency cycle: " + " -> ".join(cyc))
        if not self.cycles:
            for r in self.rows:
                declared = _int(r["declared"]) if "Wave" in self.columns else None
                if declared is not None and declared != self.wave(r["id"]):
                    self.add("warning", "plan-wave", r["line"], "pipeline %s: Wave %d, computed %d"
                             % (r["id"], declared, self.wave(r["id"])))

    def deps(self, pid):
        return [d for d in self.by_id[pid]["depends_on"] if d in self.by_id]

    def _cycles(self):
        found, seen_keys, done, stack, onstack = [], set(), set(), [], set()

        def visit(n):
            stack.append(n)
            onstack.add(n)
            for d in self.deps(n):
                if d in onstack:
                    cyc = stack[stack.index(d):]
                    k = min(range(len(cyc)), key=lambda i: cyc[i])
                    key = tuple(cyc[k:] + cyc[:k])
                    if key not in seen_keys:
                        seen_keys.add(key)
                        found.append(cyc + [d])
                elif d not in done:
                    visit(d)
            stack.pop()
            onstack.discard(n)
            done.add(n)

        for r in self.rows:
            if r["id"] not in done:
                visit(r["id"])
        return found

    def wave(self, pid):
        if pid not in self._waves:
            self._waves[pid] = 1 + max([self.wave(d) for d in self.deps(pid)] or [0])
        return self._waves[pid]


def _plan_files(root, paths):
    if paths:
        return [_resolve(root, p) for p in paths]
    hs = state.homes(root, state.find_memory(root))
    home = Path(root) / hs["plans"]["path"]
    return sorted(home.glob("*.md")) if home.is_dir() else []


def lint(root, paths=None):
    rep = kb.Report("plan lint")
    plans = pipelines = 0
    for f in _plan_files(root, paths):
        if not f.is_file():
            rep.add("error", "plan-state", state._rel(root, f), None, "plan file not found")
            continue
        p = _Plan(root, f)
        if paths is None and not p.table and p.status["line"] is None:
            continue
        plans += 1
        pipelines += len(p.rows)
        for level, check, line, message in p.findings:
            rep.add(level, check, p.rel, line, message)
    rep.counts["plans"] = plans
    rep.counts["pipelines"] = pipelines
    return rep.result()


# --- transition --------------------------------------------------------------

def _legal(frm, federated):
    out = set(TRANSITIONS.get(frm, ()))
    if frm == "review":
        out.discard("done" if federated else "landing")
    return [s for s in STATES if s in out]


def write_atomic(f, text):
    """Write text to a sibling temp file, keep the mode, then os.replace onto the real path (a
    symlinked plan keeps its link). -> None, or the error text (nothing changed)."""
    f = Path(os.path.realpath(str(f)))
    tmp = f.with_name("." + f.name + ".tmp")
    try:
        with open(str(tmp), "w", encoding="utf-8", errors="surrogateescape", newline="") as out:
            out.write(text)
        shutil.copymode(str(f), str(tmp))
        os.replace(str(tmp), str(f))
    except OSError as e:
        if tmp.exists():
            tmp.unlink()
        return "write failed: %s" % e
    return None


def transition(root, path, to):
    f = _resolve(root, path)
    res = {"ok": False, "command": "plan transition", "plan": state._rel(root, f), "from": None,
           "to": to, "changed": False, "legal": []}
    if not f.is_file():
        res["error"] = "plan file not found"
        return res
    text = _read(f, exact=True)
    st = state.plan_status(text)
    frm = st["state"]
    res["from"] = frm
    if st["line"] is None:
        res["error"] = "no `- State:` line in the first 40 lines; nothing written"
        return res
    table = state.pipeline_table(text)
    res["legal"] = _legal(frm, bool(table and "Repo" in table["columns"]))
    if to not in STATES:
        res["error"] = "unknown state %r; states: %s" % (to, ", ".join(STATES))
        return res
    if frm not in STATES:
        res["error"] = "current State %r is not one of %s; fix it by hand" % (frm, ", ".join(STATES))
        return res
    if to == frm:
        res.update(ok=True)
        return res
    if to not in res["legal"]:
        res["error"] = "illegal move %s -> %s; legal from %s: %s" % (
            frm, to, frm, ", ".join(res["legal"]) or "none (terminal)")
        return res
    lines = text.splitlines(keepends=True)
    m = STATE_LINE_RE.match(lines[st["line"] - 1])
    if not m or m.group(2) != frm:
        res["error"] = "State line %d has an unexpected shape; nothing written" % st["line"]
        return res
    lines[st["line"] - 1] = m.group(1) + to + m.group(3)
    err = write_atomic(f, "".join(lines))
    if err:
        res["error"] = err
        return res
    res.update(ok=True, changed=True, legal=_legal(to, bool(table and "Repo" in table["columns"])))
    return res


# --- commit and review writes -----------------------------------------------------

COMMIT_MESSAGE = "docs(plan): record the plan status and the hex memory"
FIELD_RE = r"^-\s+%s:"


def _tracked(root, rel):
    return state.git(root, "ls-files", "--error-unmatch", "--", rel).returncode == 0


def _dirty(root, rel):
    return bool(state.git(root, "status", "--porcelain", "--", rel).stdout.strip())


def _under(top, f):
    try:
        return Path(os.path.realpath(str(f))).relative_to(Path(os.path.realpath(str(top)))).as_posix()
    except ValueError:
        return None


def commit(root, path=None):
    from hexlib import finalize  # lazy: finalize does not import plan, but keep the graph one-way
    res = {"ok": False, "command": "plan commit", "plan": None, "branch": None, "committed": [], "skipped": [],
           "sha": None}
    top = state.toplevel(root) if state.is_git(root) else None
    if top is None:
        res["error"] = "not inside a git work tree"
        return res
    branch = state.current_branch(root)
    res["branch"] = branch
    if branch is None:
        res["error"] = "HEAD is detached: there is no feature branch to commit onto"
        return res
    if branch in {"main", "master", finalize._trunk(root)} - {None}:
        res["error"] = "`%s` is the trunk: hex commits its artifacts on the feature branch only" % branch
        return res
    if finalize._armed_for(root, branch):
        res["error"] = "an armed backup ref `backup/%s-pre-finalize` holds this branch: /hex-finalize owns it" % branch
        return res
    wanted = []
    if path:
        f = _resolve(root, path)
        if not f.is_file() or state.plan_status(_read(f))["line"] is None:
            res["error"] = "%s is not a plan file (no `- State:` line in its first 40 lines)" % path
            return res
        rel = _under(top, f)
        if rel is None:
            res["error"] = "%s is outside the repository" % path
            return res
        res["plan"] = rel
        wanted.append(rel)
    mem = state.find_memory(root)
    mem_rel = _under(top, mem) if mem else None
    if mem_rel:
        wanted.append(mem_rel)
    take = []
    for rel in wanted:
        if not _tracked(root, rel):
            res["skipped"].append({"path": rel, "reason": "untracked: stays uncommitted"})
        elif not _dirty(root, rel):
            res["skipped"].append({"path": rel, "reason": "unchanged"})
        else:
            take.append(rel)
    res["ok"] = True
    if not take:
        return res
    r = state.git(root, "commit", "--no-verify", "-q", "-m", COMMIT_MESSAGE, "--", *take)
    if r.returncode != 0:
        res.update(ok=False, error="git commit failed: %s" % (r.stderr.strip() or r.stdout.strip())[:200])
        return res
    res.update(committed=take, sha=state.git(root, "rev-parse", "HEAD").stdout.strip())
    return res


def _set_field(lines, key, value, after):
    """Set `- <key>:` inside the first 40 lines, else insert it after the `after` field's line."""
    new = "- %s %s\n" % ((key + ":").ljust(9), value)
    for i, ln in enumerate(lines[:40]):
        if re.match(FIELD_RE % key, ln):
            lines[i] = new
            return
    for name in (after, "State"):
        for i, ln in enumerate(lines[:40]):
            if re.match(FIELD_RE % name, ln):
                lines.insert(i + 1, new)
                return


def review_write(root, path, verdict, head, fix_round, stranded=()):
    f = _resolve(root, path)
    res = {"plan": state._rel(root, f), "from": None, "to": None, "wrote": [], "note": None}
    if not f.is_file():
        res["note"] = "plan file not found: nothing written"
        return res
    text = _read(f, exact=True)
    frm = state.plan_status(text)["state"]
    res["from"] = res["to"] = frm
    if frm not in ("executing", "review"):
        res["note"] = "State is %s, not executing or review: nothing written" % frm
        return res
    if frm == "executing":
        t = transition(root, path, "review")
        if not t["ok"]:
            res["note"] = "State executing -> review refused: " + t["error"]
            return res
    table = state.pipeline_table(text)
    fed = bool(table and "Repo" in table["columns"])
    approve = verdict == "Approve"
    nxt, reviewed = None, head and (approve or not fix_round)
    if approve and stranded:
        res.update(to="review", note="the stranded set is not empty (%s): State stays review" % ", ".join(
            "%s blocked by %s" % (s["id"], "+".join(s["blocked_by"])) for s in stranded))
    elif approve:
        res["to"] = "landing" if fed else "done"
        nxt = ("/hex-execute " + res["plan"]) if fed else "none"
    else:
        res["to"] = "executing"
        nxt = "/hex-execute " + res["plan"]
    if res["to"] != "review":
        t = transition(root, path, res["to"])
        if not t["ok"]:
            res.update(to="review", note="State review -> %s refused: %s" % (res["to"], t["error"]))
            return res
    res["wrote"].append("State: " + res["to"])
    lines = _read(f, exact=True).splitlines(keepends=True)
    if nxt:
        _set_field(lines, "Next", nxt, "State")
        res["wrote"].append("Next: " + nxt)
    if reviewed:
        _set_field(lines, "Reviewed", head, "Next")
        res["wrote"].append("Reviewed: " + head)
    err = write_atomic(f, "".join(lines))
    if err:
        res["note"] = err
    return res


# --- args --------------------------------------------------------------------

def _step_pipeline(sid, ids):
    if sid in ids:
        return sid
    best = None
    for pid in ids:
        if sid.startswith(pid + ".") and (best is None or len(pid) > len(best)):
            best = pid
    return best


def _steps(p):
    ids = list(p.by_id)
    steps = {}
    lines = p.lines
    for i, ln in enumerate(lines):
        m = STEP_RE.match(ln)
        if not m:
            continue
        indent, mark, sid, title = len(m.group(1)), m.group(2), m.group(3), m.group(4).strip()
        if sid in steps:
            continue
        step = {"pipeline": _step_pipeline(sid, ids), "title": title, "files": [], "covers": [],
                "done": mark in "xX", "line": i + 1}
        for ln2 in lines[i + 1:]:
            if ln2.strip() and len(ln2) - len(ln2.lstrip()) <= indent:
                break
            sm = SUB_RE.match(ln2)
            if sm and sm.group(1) == "Files":
                step["files"] += _file_tokens(sm.group(2))
            elif sm:
                step["covers"] += ID_RE.findall(sm.group(2))
        steps[sid] = step
    return steps


def _critical(p):
    for i, ln in enumerate(p.lines):
        m = CRIT_RE.match(ln)
        if not m:
            continue
        out = []
        for seg in re.split(r"→|->", m.group(1)):
            seg = _clean(seg).strip("[]() ")
            tok = re.match(r"[\w.\-]+", seg)
            if tok and tok.group(0) in p.by_id:
                out.append(tok.group(0))
        return out
    return []


def args(root, path):
    f = _resolve(root, path)
    res = {"ok": False, "command": "plan args", "plan": state._rel(root, f)}
    if not f.is_file():
        res["errors"] = [{"check": "plan-state", "path": res["plan"], "line": None, "message": "plan file not found"}]
        return res
    p = _Plan(root, f)
    errors = [{"check": c, "path": p.rel, "line": ln, "message": msg} for lv, c, ln, msg in p.findings
              if lv == "error" and c in ("plan-deps", "plan-cycle")]
    if not p.table or "Pipeline" not in p.columns:
        errors.insert(0, {"check": "plan-columns", "path": p.rel, "line": None, "message": "no pipeline table"})
    if errors:
        res["errors"] = errors
        return res
    steps = _steps(p)
    chains, pipelines, edges, waves = [], [], [], {}
    for r in p.rows:
        pid = r["id"]
        own = [sid for sid, s in steps.items() if s["pipeline"] == pid]
        if not own:
            steps[pid] = {"pipeline": pid, "title": r["scope"], "files": r["files"], "done": r["status"] == "merged",
                          "covers": ID_RE.findall(r["scope"]), "line": r["line"]}
            own = [pid]
        w = p.wave(pid)
        waves.setdefault(w, []).append(pid)
        chains.append(own)
        edges += [[d, pid] for d in p.deps(pid)]
        pipelines.append({"id": pid, "repo": r["repo"], "scope": r["scope"], "files": r["files"],
                          "depends_on": p.deps(pid), "marks": r["marks"], "status": r["status"],
                          "wave": w, "steps": own})
    ready = [r["id"] for r in p.rows
             if r["status"] == "pending" and all(p.by_id[d]["status"] == "merged" for d in p.deps(r["id"]))]
    crit = _critical(p)
    ready.sort(key=lambda pid: (pid not in crit, crit.index(pid) if pid in crit else 0))  # critical path first
    res.update(ok=True, state=p.status["state"], federated=p.federated, pipelines=pipelines, steps=steps,
               chains=chains, edges=edges, waves=[waves[k] for k in sorted(waves)],
               critical_path=crit, ready=ready)
    return res


# --- CLI ---------------------------------------------------------------------

def _finding_lines(res):
    out = []
    for level, key in (("ERROR", "errors"), ("WARN", "warnings")):
        for f in res.get(key, []):
            out.append("%s %s %s%s: %s" % (level, f["check"], f["path"], ":%s" % f["line"] if f["line"] else "",
                                          f["message"]))
    return out


def cli_lint(a, root):
    res = lint(root, a.plans or None)
    c = res["counts"]
    lines = _finding_lines(res) + ["plan lint: %s (%d plans, %d pipelines, %d errors, %d warnings)" % (
        "ok" if res["ok"] else "FAILED", c["plans"], c["pipelines"], len(res["errors"]), len(res["warnings"]))]
    return res, lines, 0 if res["ok"] else 1


def cli_transition(a, root):
    res = transition(root, a.plan, a.state)
    if not res["ok"]:
        return res, ["plan transition: refused: " + res["error"]], 1
    verb = "%s -> %s" % (res["from"], res["to"]) if res["changed"] else "%s (no change)" % res["to"]
    return res, ["plan transition: %s: %s" % (res["plan"], verb)], 0


def cli_commit(a, root):
    res = commit(root, a.plan)
    if not res["ok"]:
        return res, ["plan commit: refused: " + res["error"]], 1
    lines = ["plan commit: %s" % ("%s on %s" % (", ".join(res["committed"]), res["branch"]) if res["committed"]
                                  else "nothing to commit")]
    return res, lines + ["  skipped %s: %s" % (s["path"], s["reason"]) for s in res["skipped"]], 0


def cli_args(a, root):
    res = args(root, a.plan)
    if not res["ok"]:
        return res, _finding_lines({"errors": res["errors"]}) + ["plan args: invalid graph"], 1
    lines = ["plan: %s  state: %s  federated: %s" % (res["plan"], res["state"], res["federated"])]
    for i, w in enumerate(res["waves"], 1):
        lines.append("wave %d: %s" % (i, " ".join(w)))
    for pl in res["pipelines"]:
        lines.append("%s [%s] after %s: %s" % (pl["id"], pl["status"], ",".join(pl["depends_on"]) or "-",
                                              " ".join(pl["steps"])))
    lines.append("critical path: " + (" -> ".join(res["critical_path"]) or "(none)"))
    lines.append("ready: " + (" ".join(res["ready"]) or "(none)"))
    return res, lines, 0


def register(sub):
    p = sub.add_parser("plan", help="lint, transition and graph a plan").add_subparsers(
        dest="plan_cmd", required=True)
    lp = p.add_parser("lint", help="check State, table columns, file sets, dependencies")
    lp.add_argument("plans", nargs="*")
    lp.set_defaults(func=cli_lint)
    tp = p.add_parser("transition", help="move a plan's State along a legal edge")
    tp.add_argument("plan")
    tp.add_argument("state")
    tp.set_defaults(func=cli_transition)
    cp = p.add_parser("commit", help="commit the tracked plan file and hex.md on the feature branch")
    cp.add_argument("plan", nargs="?")
    cp.set_defaults(func=cli_commit)
    ap = p.add_parser("args", help="the pipeline graph as JSON for the driver")
    ap.add_argument("plan")
    ap.set_defaults(func=cli_args)
    for x in (lp, tp, cp, ap):
        x.add_argument("--json", action="store_true")


def selftest():
    import tempfile
    failures = []
    text = ("# Plan: t\n\n## Status\n\n- State:   executing   <!-- c -->\n\n"
            "| Pipeline | Scope | Expected Files | Wave | Depends on | Marks | Status |\n|---|---|---|---|---|---|---|\n"
            "| P1 | C-001 | `a/` | 1 | — | | merged |\n| P2 | C-002 | `b.py` | 2 | P1 | | pending |\n\n"
            "**Critical path:** P1 → P2\n")
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        f = root / ".agents" / "plans" / "t.md"
        f.parent.mkdir(parents=True)
        f.write_text(text, encoding="utf-8")
        if not lint(root)["ok"]:
            failures.append("plan: a clean plan lints ok")
        a = args(root, f)
        if not a["ok"] or a["waves"] != [["P1"], ["P2"]] or a["ready"] != ["P2"]:
            failures.append("plan: args waves and ready")
        r = transition(root, f, "review")
        if not r["ok"] or "State:   review   <!--" not in f.read_text(encoding="utf-8"):
            failures.append("plan: legal transition keeps padding and comment")
        if transition(root, f, "planning")["ok"] or any(x.name.endswith(".tmp") for x in f.parent.iterdir()):
            failures.append("plan: illegal transition refused, no tmp file left")
    return failures
