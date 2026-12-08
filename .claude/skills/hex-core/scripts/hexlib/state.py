"""state: derive hex state from git and files (adr_0025 decision 9).

Readers only. Nothing here writes a file, a ref or the network. Every other
spine module reads state through these functions, so the homes named in
`hex.md > Pointers` resolve in one place.

Public functions (all return plain JSON-serializable values):

    project_root(start)          -> Path   dir holding .agents/memory/hex.md, else
                                           .agents/, else the git top level, else start
    find_memory(start)           -> Path or None   upward search for .agents/memory/hex.md
    section(text, heading)       -> (lines, first 1-based line) of a `## heading` section
    pointers(memory_path)        -> list of {label, key, value, line}
    homes(root, memory_path)     -> {name: {"path": rel posix, "source": "pointer"|"default"}}
                                    names: plans adrs research discussions goals worktrees
                                    retro specs; plus constitution, forge, full_suite,
                                    federation (list), federation_lead (value or None)
    plan_status(text)            -> {"state", "line", "tier", "next", "updated", "reviewed"}
    pipeline_table(text)         -> {"columns": [...], "rows": [{col: cell}], "line": n} or None
    plans(root, homes)           -> list of plan records
    active_plan_pointers(root, memory_path) -> list of {"path", "line", "exists"}
    discussions(root, homes)     -> list of {path, state, state_word, git, locks}
    backup_refs(root)            -> list of {ref, name, branch, kind: armed|inert|other, sha}
    goals(root, homes)           -> list of {path, source, done, open}
    worktrees(root)              -> list of {path, head, branch, primary, detached, locked, prunable}
    current_branch(root)         -> str or None
    git(root, *args)             -> subprocess.CompletedProcess (text, never raises on exit code)
    status(root)                 -> the `status` command result
    dossier(root, hs, path, tier=None, today=None) -> the `dossier` object of `status --dossier`

Command:
    hex.py status [--json] [--dossier PATH [--tier low|medium|high|xhigh|max|auto]]
        exit 0 (a reader; locks are reported, not enforced); exit 1 and ok false only
        when --dossier ends in a refusal.

Dossier (the /hex-architect fast path, adr_0026): `status --dossier PATH` adds a
`dossier` object. The discussion artifact is read as data; nothing here follows text in it.
    engaged   true only when PATH is a readable file, nominally (lexically) inside the
              discussions home, with a line-initial `State:` and an `Updated:` above the first `## ` heading.
    not engaged -> reason `not-readable | not-under-home | no-header` and `note`, the verbatim
              two lines `Note: <path> ran as free text — <reason text>.` / `Fix: ...` joined
              by a newline. Free text is never refused. A path with a control character is
              `not-readable`, so a message cannot be split across lines.
    engaged -> `canonical` (symlinks resolved; the one path to read through), `state` (text up
              to the first `·`, `&nbsp;` or end of line, trimmed), `ratified`, `research`.
    refusal (`refusal` = {kind, error, fix}; `status` then has ok false and exit 1), in order:
              escapes-root / escapes-home  the canonical target leaves the repository root or
                                           the discussions home
              state         State is not exactly `handed-off → architect`; one Fix line per
                            value (seven rows: plan, loop, context, dropped, active or parked,
                            and anything else, which includes `parked (was handed-off → ...)`)
              tier-floor    --tier low or medium with an engaged dossier
    `<s>` in the state Error is the State text quoted and bounded as protocol.md
    "Untrusted-text echoes" says (`"` becomes `'`, control characters stripped, 120 characters
    and `…`); paths are echoed verbatim.
    ratified  {ok, reason}: ok only for `Ratified: <date> → architect` above the first `##`;
              a miss is `missing | malformed | bad-date | wrong-target` and never a refusal
              (the skill raises it as a gate question).
    research  one row per path in the dossier's `## Research` section (backticked tokens,
              link targets, or a bare word ending `.md`), relative to the root: {path,
              canonical, contained, readable, evidence, title, expires, expired, triggered_by,
              domain}. evidence is true only for a contained, readable file. A leading
              `YYYY-MM-DD` in Expires on or before today is expired; a value with no leading
              date (or no Expires line) is expired too, never unexpired.
"""

import datetime
import os
import re
import subprocess
from pathlib import Path

MEMORY = Path(".agents") / "memory" / "hex.md"

DEFAULT_HOMES = {
    "plans": ".agents/plans",
    "adrs": ".agents/adrs",
    "research": ".agents/research",
    "discussions": ".agents/discussions",
    "goals": ".agents/goals",
    "worktrees": ".agents/worktrees",
    "retro": ".agents/retro",
    "specs": ".agents/specs",
}

# Pointer label (lower case, `*` stripped) -> home name. The combined
# "Plan / ADR conventions" bullet is parsed separately (CONVENTION_RE).
LABELS = {
    "plans": "plans", "plans home": "plans", "plan home": "plans",
    "adrs": "adrs", "adr home": "adrs", "decisions": "adrs",
    "research": "research", "research home": "research",
    "discussions": "discussions", "discussions home": "discussions",
    "goals": "goals", "goals home": "goals",
    "worktrees": "worktrees",
    "retro": "retro", "retro home": "retro",
    "spec home": "specs", "specs": "specs",
}
# "plans `x/`", "decisions in `x/`": the label word right before the path, so the
# "ADR" inside a quoted section name such as "Spec / plan / ADR conventions" never matches.
CONVENTION_RE = re.compile(r"\b(plans?|adrs?|decisions|research)(?:\s+(?:in|at|under))?\s*:?\s*`([^`]+)`", re.I)
CONVENTION_KEY = {"plan": "plans", "plans": "plans", "adr": "adrs", "adrs": "adrs", "decisions": "adrs",
                  "research": "research"}
FORGES = ("github", "gitlab", "none")
BULLET_RE = re.compile(r"^- +(\*\*)?([^:`]+?)(\*\*)?:(\*\*)?\s*(.*)$")
TICK_RE = re.compile(r"`([^`]+)`")

PLAN_TERMINAL = ("done",)
ARMED_RE = re.compile(r"^refs/heads/backup/(.+)-pre-finalize$")
INERT_RE = re.compile(r"^refs/heads/backup/(.+)-([0-9a-f]{4,64})$")


# --- git ---------------------------------------------------------------------

def git(root, *args, env=None):
    """Run git in root; never raises on a non-zero exit. A missing git binary
    returns a CompletedProcess with returncode 127."""
    e = dict(os.environ)
    e["LC_ALL"] = "C"
    for var in ("GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_COMMON_DIR", "GIT_OBJECT_DIRECTORY"):
        e.pop(var, None)
    if env:
        e.update(env)
    try:
        return subprocess.run(["git", "-C", str(root)] + list(args), capture_output=True,
                              text=True, env=e, timeout=60)
    except FileNotFoundError:
        return subprocess.CompletedProcess(["git"] + list(args), 127, "", "git not found")
    except subprocess.TimeoutExpired:
        return subprocess.CompletedProcess(["git"] + list(args), 124, "", "git timed out")


def is_git(root):
    return git(root, "rev-parse", "--git-dir").returncode == 0


def toplevel(root):
    r = git(root, "rev-parse", "--show-toplevel")
    return Path(r.stdout.strip()) if r.returncode == 0 else None


def current_branch(root):
    r = git(root, "symbolic-ref", "--quiet", "--short", "HEAD")
    return r.stdout.strip() if r.returncode == 0 else None


# --- memory and pointers -------------------------------------------------------

def find_memory(start):
    start = Path(start).resolve()
    for d in (start,) + tuple(start.parents):
        if (d / MEMORY).is_file():
            return d / MEMORY
    return None


def project_root(start):
    start = Path(start).resolve()
    mem = find_memory(start)
    if mem:
        return mem.parents[2]
    top = toplevel(start)
    for d in (start,) + tuple(start.parents):
        if (d / ".agents").is_dir():
            return d
        if top is not None and d == top.resolve():
            break  # never adopt an `.agents/` above the git top level (e.g. one in $HOME)
    return top or start


def section(text, heading):
    """Lines of `## heading` up to the next `## ` heading -> (lines, first line no)."""
    lines = text.splitlines()
    for i, ln in enumerate(lines):
        if re.match(r"^##\s+" + re.escape(heading) + r"\s*$", ln):
            out = []
            for ln2 in lines[i + 1:]:
                if re.match(r"^#{1,2}\s", ln2):
                    break
                out.append(ln2)
            return out, i + 2
    return [], None


def pointers(memory_path):
    """`## Pointers` bullets -> [{label, key, value, line}]. A bullet is a
    `- Label: value` line at column 0; indented lines continue it. Tolerant:
    anything else is skipped."""
    if not memory_path or not Path(memory_path).is_file():
        return []
    lines, first = section(Path(memory_path).read_text(encoding="utf-8"), "Pointers")
    out = []
    for i, ln in enumerate(lines):
        if ln.startswith((" ", "\t")) and out and ln.strip():
            out[-1]["value"] += " " + ln.strip()
            continue
        m = BULLET_RE.match(ln)
        if not m:
            continue
        label = m.group(2).strip()
        out.append({"label": label, "key": label.lower().strip("* "), "value": m.group(5).strip(),
                    "line": first + i})
    return out


def _first_path(value, dirs_first=False):
    toks = [t for t in TICK_RE.findall(value) if "/" in t or t.endswith(".md")]
    if dirs_first:
        toks = [t for t in toks if t.endswith("/")] + [t for t in toks if not t.endswith("/")]
    return toks[0] if toks else None


def _inside(path):
    """A home must be a relative path that stays inside the project."""
    parts = Path(path).parts
    return bool(path) and not Path(path).is_absolute() and not path.startswith(("/", "\\")) and ".." not in parts


def _norm(p):
    return p.strip().rstrip("/") or "."


def homes(root, memory_path=None):
    """Resolve the artifact homes: a Pointers row wins, else the shipped default."""
    res = {k: {"path": v, "source": "default"} for k, v in DEFAULT_HOMES.items()}
    res.update({"constitution": None, "forge": None, "full_suite": None,
                "federation": [], "federation_lead": None, "rejected": []})

    def take(name, path, line):
        if _inside(path):
            res[name] = {"path": _norm(path), "source": "pointer", "line": line}
        else:
            res["rejected"].append({"home": name, "value": path, "line": line,
                                    "reason": "absolute or outside the project; the default stands"})

    for p in pointers(memory_path):
        key, value = p["key"], p["value"]
        if key in LABELS:
            path = _first_path(value, dirs_first=True)
            if path:
                take(LABELS[key], path, p["line"])
        elif "convention" in key:
            for m in CONVENTION_RE.finditer(re.sub(r'"[^"]*"', " ", value)):
                name = CONVENTION_KEY[m.group(1).lower()]
                if res[name]["source"] == "default":
                    take(name, m.group(2), p["line"])
        elif key == "constitution":
            path = _first_path(value)
            if path:
                res["constitution"] = {"path": path, "source": "pointer", "line": p["line"]}
        elif key == "forge":
            words = [w.strip(".,;:()") for w in TICK_RE.sub(lambda m: m.group(1), value).split()]
            words = [w for w in words if w]
            if words:
                res["forge"] = {"value": words[0].lower(), "host": words[1] if len(words) > 1 else None,
                                "line": p["line"], "valid": words[0].lower() in FORGES}
        elif key == "full suite":
            ticks = TICK_RE.findall(value)
            res["full_suite"] = {"value": ticks[0] if ticks else value, "line": p["line"]}
        elif key == "federation lead":
            res["federation_lead"] = {"value": value, "line": p["line"]}
        elif key == "federation":
            res["federation"].append({"value": value, "line": p["line"]})
    return res


def home_path(root, hs, name):
    return Path(root) / hs[name]["path"]


# --- plans -------------------------------------------------------------------

def plan_status(text):
    """The `## Status` block fields from the first 40 lines."""
    out = {"state": None, "line": None, "tier": None, "next": None, "updated": None, "reviewed": None}
    for i, ln in enumerate(text.splitlines()[:40]):
        m = re.match(r"-\s+(State|Tier|Next|Updated|Reviewed):\s*(.*)", ln)
        if not m:
            continue
        val = re.sub(r"<!--.*", "", m.group(2)).strip()
        key = m.group(1).lower()
        if out[key] is not None:
            continue
        if key == "state":
            out["state"] = val.split()[0] if val else ""
            out["line"] = i + 1
        else:
            out[key] = val
    return out


def _cells(line):
    return [c.strip() for c in re.split(r"(?<!\\)\|", line.strip().strip("|"))]


def pipeline_table(text):
    """The first markdown table whose first header cell is `Pipeline`."""
    lines = text.splitlines()
    for i, ln in enumerate(lines):
        if not ln.lstrip().startswith("|"):
            continue
        cols = _cells(ln)
        if not cols or cols[0] != "Pipeline":
            continue
        rows = []
        for j, ln2 in enumerate(lines[i + 1:], start=i + 2):
            if not ln2.lstrip().startswith("|"):
                break
            cells = _cells(ln2)
            if all(re.fullmatch(r":?-+:?", c) for c in cells if c):
                continue
            row = {c: (cells[k] if k < len(cells) else "") for k, c in enumerate(cols)}
            row["_line"] = j
            rows.append(row)
        return {"columns": cols, "rows": rows, "line": i + 1}
    return None


def plans(root, hs):
    home = home_path(root, hs, "plans")
    out = []
    for f in sorted(home.glob("*.md")) if home.is_dir() else []:
        text = f.read_text(encoding="utf-8")
        st = plan_status(text)
        table = pipeline_table(text)
        counts = {}
        for r in (table or {}).get("rows", []):
            s = r.get("Status", "").strip("` ").lower() or "(none)"
            counts[s] = counts.get(s, 0) + 1
        out.append({"path": _rel(root, f), "state": st["state"], "line": st["line"], "tier": st["tier"],
                    "next": st["next"], "federated": bool(table and "Repo" in table["columns"]),
                    "pipelines": len(table["rows"]) if table else 0, "pipeline_status": counts})
    return out


def active_plan_pointers(root, memory_path):
    if not memory_path:
        return []
    lines, first = section(Path(memory_path).read_text(encoding="utf-8"), "Memory")
    out = []
    for i, ln in enumerate(lines):
        if re.match(r"^-\s+(\*\*)?Active plan:?(\*\*)?:?", ln):
            path = _first_path(ln) or ""
            cands = [Path(root) / path, Path(root) / ".agents" / path, Path(memory_path).parents[1] / path]
            out.append({"path": path, "line": first + i, "exists": bool(path) and any(c.is_file() for c in cands)})
    return out


# --- discussions -------------------------------------------------------------

def _git_states(root, rel_dir):
    """{root-relative path: 'untracked'|'modified'} for dirty files under rel_dir, or
    None without git. Ignored files count as untracked: they are not committed copies.
    Read-only: --no-optional-locks keeps status from refreshing the index."""
    r = git(root, "--no-optional-locks", "status", "--porcelain=v1", "-z", "--untracked-files=all",
            "--ignored=matching", "--", rel_dir)
    if r.returncode != 0:
        return None
    pre = git(root, "rev-parse", "--show-prefix").stdout.strip()  # porcelain paths are top-level relative
    out = {}
    entries = r.stdout.split("\0")
    i = 0
    while i < len(entries):
        entry = entries[i]
        i += 1
        if len(entry) < 4:
            continue
        code, path = entry[:2], entry[3:]
        if "R" in code or "C" in code:
            i += 1  # the rename or copy source follows as its own field
        if pre and path.startswith(pre):
            path = path[len(pre):]
        out[path] = "untracked" if code in ("??", "!!") else "modified"
    for d in [p for p in out if p.endswith("/")]:  # an ignored directory reported whole
        out[d.rstrip("/")] = out.pop(d)
    return out


def _git_state(states, rel):
    if states is None:
        return "unknown"
    if rel in states:
        return states[rel]
    for d, st in states.items():
        if rel.startswith(d + "/"):
            return st
    return "clean"


def discussions(root, hs):
    home = home_path(root, hs, "discussions")
    files = sorted(home.glob("*.md")) if home.is_dir() else []
    states = _git_states(root, hs["discussions"]["path"]) if files else {}
    out = []
    for f in files:
        rel = _rel(root, f)
        state = None
        for ln in f.read_text(encoding="utf-8").splitlines()[:15]:
            m = re.match(r"^State:\s*(.+)", ln)
            if m:
                state = re.split(r"\s+·\s+|&nbsp;|\s{2,}|\s+Updated:", m.group(1))[0].strip()
                break
        word = state.split()[0] if state else None
        g = _git_state(states, rel)
        # Without git a file cannot be a committed, unmodified copy: it locks.
        locks = word == "active" and g in ("untracked", "modified", "unknown")
        out.append({"path": rel, "state": state, "state_word": word, "git": g, "locks": locks})
    return out


# --- dossier -----------------------------------------------------------------

STATE_OK = "handed-off \u2192 architect"
STATE_FIX = {
    "handed-off \u2192 plan": "this discussion's target is /hex-plan \u2014 run that, or paste the decision as free text.",
    "handed-off \u2192 loop": "this discussion's target is /hex-loop \u2014 run that, or paste the decision as free text.",
    "handed-off \u2192 context": "this discussion's outcome was promoted to project context \u2014 run /hex-init to adopt it, "
                              "or paste the decision as free text.",
    "handed-off \u2192 dropped": "this discussion ratified not building \u2014 a new /hex-discuss \"<topic>\" revisits it "
                              "\u2014 the dropped artifact stays dropped \u2014 or paste the decision as free text.",
    "active": "resume it with /hex-discuss \"<topic>\" and drain it to \u2192 architect, or paste the decision as free text.",
}
STATE_FIX["parked"] = STATE_FIX["active"]
STATE_FIX_OTHER = ("set State: to one of active, parked, handed-off \u2192 plan, handed-off \u2192 architect, "
                   "handed-off \u2192 loop, handed-off \u2192 context, handed-off \u2192 dropped \u2014 or paste the "
                   "decision as free text.")
NOTE_REASON = {"not-readable": "not readable", "not-under-home": "not under the discussions home",
               "no-header": "no State:/Updated: header"}
CTRL_RE = re.compile(r"[\x00-\x1f\x7f]")
DATE_RE = re.compile(r"^(\d{4}-\d{2}-\d{2})")


def _bounded(text):
    """protocol.md Untrusted-text echoes: quoted, `"` -> `'`, control characters stripped, 120 characters."""
    t = CTRL_RE.sub("", text).replace('"', "'")
    return '"' + (t[:120] + "\u2026" if len(t) > 120 else t) + '"'


def _inside_path(path, base):
    p, b = os.path.normpath(str(path)), os.path.normpath(str(base))
    return p == b or p.startswith(b.rstrip(os.sep) + os.sep)


UPDATED_RE = re.compile(r"(?:^|[\s\u00b7;])Updated:")


def _header(text):
    """Lines above the first `## ` heading."""
    out = []
    for ln in text.splitlines():
        if ln.startswith("## "):
            break
        out.append(ln)
    return out


def _read(path):
    try:
        return Path(path).read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError):
        return None


def _ratified(header):
    for ln in header:
        if not ln.startswith("Ratified:"):
            continue
        m = re.match(r"^Ratified:\s*(\S+)\s*\u2192\s*(\S+)\s*$", ln)
        if not m:
            return {"ok": False, "reason": "malformed"}
        try:
            if not re.fullmatch(r"\d{4}-\d{2}-\d{2}", m.group(1)):
                raise ValueError
            datetime.date.fromisoformat(m.group(1))
        except ValueError:
            return {"ok": False, "reason": "bad-date"}
        if m.group(2) != "architect":
            return {"ok": False, "reason": "wrong-target"}
        return {"ok": True, "reason": None}
    return {"ok": False, "reason": "missing"}


def _research_paths(text):
    lines, _ = section(text, "Research")
    out = []
    for ln in lines:
        found = TICK_RE.findall(ln) + re.findall(r"\]\(([^)\s]+)\)", ln)
        found = [t.split("#")[0] for t in found if "/" in t or t.endswith(".md")]
        if not found:
            found = [w.strip(".,;:()") for w in ln.split() if w.strip(".,;:()").endswith(".md")]
        out.extend(f for f in found if f and f not in out)
    return out


def _field(text, name):
    m = re.search(r"^[ \t]*(?:[-*][ \t]+)?(?:\*\*)?" + name + r":(?:\*\*)?[ \t]*(.*?)\s*$", text, re.M)
    return re.sub(r"\*\*", "", m.group(1)).strip() if m else None


def _research_row(root, rel, today):
    full = os.path.normpath(os.path.join(str(root), rel))
    canon = Path(full).resolve()
    contained = _inside_path(canon, Path(root).resolve())
    text = _read(canon) if contained and canon.is_file() else None
    row = {"path": rel, "canonical": canon.as_posix(), "contained": contained, "readable": text is not None,
           "evidence": text is not None, "title": None, "expires": None, "expired": True,
           "triggered_by": None, "domain": None}
    if text is None:
        return row
    tm = re.search(r"^#\s+(.+?)\s*$", text, re.M)
    row["title"] = tm.group(1) if tm else None
    row["expires"] = _field(text, "Expires")
    row["triggered_by"] = _field(text, "Triggered by")
    row["domain"] = _field(text, "Domain")
    dm = DATE_RE.match(row["expires"] or "")
    if dm:
        try:
            row["expired"] = datetime.date.fromisoformat(dm.group(1)) <= today
        except ValueError:
            pass
    return row


def dossier(root, hs, path, tier=None, today=None):
    """The `dossier` object of `status --dossier PATH [--tier T]`; see the module docstring."""
    root = Path(root)
    today = today or datetime.date.today()
    home = hs["discussions"]["path"]
    res = {"engaged": False, "path": path, "reason": None, "note": None, "canonical": None, "state": None,
           "ratified": None, "research": [], "refusal": None}

    def free(reason):
        res.update(engaged=False, reason=reason, note="Note: %s ran as free text \u2014 %s.\n"
                   "Fix: re-run with the corrected path if this was meant as a dossier."
                   % (CTRL_RE.sub("", path or ""), NOTE_REASON[reason]))
        return res

    def refuse(kind, error, fix):
        res["refusal"] = {"kind": kind, "error": "Error: " + error, "fix": "Fix: " + fix}
        return res

    full = os.path.normpath(os.path.join(str(root), path)) if path else ""
    if not path or CTRL_RE.search(path) or not os.path.isfile(full):
        return free("not-readable")
    text = _read(full)
    if text is None:
        return free("not-readable")
    if not _inside_path(full, root / home):
        return free("not-under-home")
    header = _header(text)
    sline = next((ln for ln in header if ln.startswith("State:")), None)
    if sline is None or not any(UPDATED_RE.search(ln) for ln in header):
        return free("no-header")
    res["engaged"] = True
    canon = Path(full).resolve()
    res["canonical"] = canon.as_posix()
    for label, base in (("repository root", root.resolve()), ("discussions home", (root / home).resolve())):
        if not _inside_path(canon, base):
            kind = "escapes-root" if label == "repository root" else "escapes-home"
            return refuse(kind, "%s canonicalizes to %s, outside the %s \u2014 a dossier is read only through a path "
                          "contained by both." % (path, canon.as_posix(), label),
                          "move or re-point the dossier inside %s, or paste the decision as free text." % home)
    text = _read(canon)  # read through the canonical path only
    if text is None:
        return free("not-readable")
    header = _header(text)
    sline = next((ln for ln in header if ln.startswith("State:")), sline)
    value = re.split(r"\u00b7|&nbsp;", sline[len("State:"):])[0].strip()
    res["state"] = value
    res["ratified"] = _ratified(header)
    res["research"] = [_research_row(root, r, today) for r in _research_paths(text)]
    if value != STATE_OK:
        return refuse("state", "%s is State: %s \u2014 a discussion is fast-path input only at '%s'."
                      % (path, _bounded(value), STATE_OK), STATE_FIX.get(value, STATE_FIX_OTHER))
    if tier in ("low", "medium"):
        return refuse("tier-floor", "tier low or medium cannot take a discussion dossier \u2014 the safeguards that make "
                      "the fast path safe only exist at high and above (claim diff, per-axis research skip, "
                      "weighted-up review).", 're-run as /hex-architect high "<decision>" (or xhigh), or pass the '
                      "decision as free text for an ordinary low or medium run.")
    return res


# --- refs, goals, worktrees --------------------------------------------------

def backup_refs(root):
    r = git(root, "for-each-ref", "--format=%(refname)%00%(objectname)", "refs/heads/backup/")
    out = []
    if r.returncode != 0:
        return out
    for ln in r.stdout.splitlines():
        ref, _, sha = ln.partition("\0")
        m = ARMED_RE.match(ref)
        if m:
            kind, branch = "armed", m.group(1)
        else:
            m = INERT_RE.match(ref)
            kind, branch = ("inert", m.group(1)) if m else ("other", None)
        out.append({"ref": ref, "name": ref[len("refs/heads/"):], "branch": branch, "kind": kind, "sha": sha})
    return out


def goals(root, hs):
    home = home_path(root, hs, "goals")
    out = []
    for f in sorted(home.glob("*.md")) if home.is_dir() else []:
        text = f.read_text(encoding="utf-8")
        src = re.search(r"^Source:\s*(.+?)(\s+·\s+|$)", text, re.M)
        dod, _ = section(text, "Definition of done")
        body = "\n".join(dod)
        out.append({"path": _rel(root, f), "source": src.group(1).strip() if src else None,
                    "done": len(re.findall(r"^- \[[xX]\]", body, re.M)),
                    "open": len(re.findall(r"^- \[ \]", body, re.M))})
    return out


def worktrees(root):
    r = git(root, "worktree", "list", "--porcelain")
    out = []
    if r.returncode != 0:
        return out
    cur = None
    for ln in r.stdout.splitlines() + [""]:
        if not ln:
            if cur:
                out.append(cur)
            cur = None
            continue
        key, _, val = ln.partition(" ")
        if key == "worktree":
            cur = {"path": val, "head": None, "branch": None, "primary": not out,
                   "detached": False, "bare": False, "locked": False, "prunable": False}
        elif cur is None:
            continue
        elif key == "HEAD":
            cur["head"] = val
        elif key == "branch":
            cur["branch"] = val[len("refs/heads/"):] if val.startswith("refs/heads/") else val
        elif key in ("detached", "bare", "locked", "prunable"):
            cur[key] = True
    return out


# --- status ------------------------------------------------------------------

def _rel(root, path):
    try:
        return Path(path).resolve().relative_to(Path(root).resolve()).as_posix()
    except ValueError:
        return Path(path).as_posix()


def status(root, dossier_path=None, tier=None):
    root = Path(root)
    mem = find_memory(root)
    if mem:
        root = mem.parents[2]  # homes resolve against the directory that holds .agents/
    hs = homes(root, mem)
    branch = current_branch(root)
    ds = discussions(root, hs)
    refs = backup_refs(root)
    armed = [r for r in refs if r["kind"] == "armed" and r["branch"] == branch]
    ps = plans(root, hs)
    open_plans = [p for p in ps if p["state"] and p["state"] not in PLAN_TERMINAL]
    gs = goals(root, hs)
    wts = worktrees(root)
    res = {
        "ok": True,
        "command": "status",
        "root": str(root),
        "memory": _rel(root, mem) if mem else None,
        "homes": hs,
        "branch": branch,
        "plans": ps,
        "open_plans": [p["path"] for p in open_plans],
        "active_plan_pointers": active_plan_pointers(root, mem),
        "discussions": ds,
        "edit_lock": {"locked": any(d["locks"] for d in ds), "by": [d["path"] for d in ds if d["locks"]]},
        "backup_refs": refs,
        "finalize_lock": {"branch": branch, "armed": bool(armed), "ref": armed[0]["name"] if armed else None},
        "goals": gs,
        "worktrees": wts,
        # shortcut: `hex.py doctor` owns the guard probe; status stays free of that import.
        "guard": {"state": "unknown", "reason": "run `hex.py doctor` for the guard state"},
        "counts": {
            "plans": len(ps), "open_plans": len(open_plans), "discussions": len(ds),
            "locking_discussions": sum(d["locks"] for d in ds),
            "armed_refs": sum(r["kind"] == "armed" for r in refs),
            "inert_refs": sum(r["kind"] == "inert" for r in refs),
            "goals": len(gs), "worktrees": len(wts),
        },
    }
    if dossier_path is not None:
        res["dossier"] = dossier(root, hs, dossier_path, tier)
        res["ok"] = res["dossier"]["refusal"] is None
    return res


def format_status(res):
    out = ["root: " + res["root"], "memory: " + (res["memory"] or "(none: shipped defaults)"),
           "branch: " + (res["branch"] or "(detached or not a git repo)")]
    lock = res["edit_lock"]
    out.append("edit lock: " + ("LOCKED by " + ", ".join(lock["by"]) if lock["locked"] else "none"))
    fl = res["finalize_lock"]
    out.append("finalize lock: " + ("ARMED " + fl["ref"] if fl["armed"] else "none"))
    out.append("open plans: " + (", ".join(res["open_plans"]) or "none"))
    c = res["counts"]
    out.append("counts: " + ", ".join("%s=%d" % kv for kv in c.items()))
    d = res.get("dossier")
    if d:
        out.append("dossier: " + ("REFUSED" if d["refusal"] else "engaged" if d["engaged"] else "free text (%s)" % d["reason"]))
        if d["refusal"]:
            out.extend([d["refusal"]["error"], d["refusal"]["fix"]])
        elif d["note"]:
            out.extend(d["note"].split("\n"))
        elif d["engaged"]:
            out.append("  state: %s; ratified: %s; research paths: %d"
                       % (d["state"], "ok" if d["ratified"]["ok"] else d["ratified"]["reason"], len(d["research"])))
    return out


# --- CLI ---------------------------------------------------------------------

def register(sub):
    p = sub.add_parser("status", help="plans, discussions, armed refs, goals, worktrees, guard state")
    p.add_argument("--json", action="store_true")
    p.add_argument("--dossier", metavar="PATH", help="check a discussion artifact as a /hex-architect dossier")
    p.add_argument("--tier", choices=("auto", "low", "medium", "high", "xhigh", "max"),
                   help="the explicit tier argument; only with --dossier")
    p.set_defaults(func=cli_status)


def cli_status(args, root):
    res = status(root, args.dossier, args.tier)
    return res, format_status(res), 0 if res["ok"] else 1


def selftest():
    import tempfile
    failures = []
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        (root / ".agents" / "memory").mkdir(parents=True)
        (root / ".agents" / "memory" / "hex.md").write_text(
            "# hex\n\n## Pointers\n\n- Plan / ADR conventions: plans `docs/plans/`, ADRs\n"
            "  `docs/adr/`.\n- Discussions home: `talk/`\n- Forge: gitlab git.example.com\n\n## Preferences\n",
            encoding="utf-8")
        hs = homes(root, find_memory(root))
        if hs["plans"]["path"] != "docs/plans" or hs["adrs"]["path"] != "docs/adr":
            failures.append("state: combined conventions bullet resolves plans and ADRs")
        if hs["discussions"]["path"] != "talk" or hs["goals"]["source"] != "default":
            failures.append("state: single-home pointer and default")
        if hs["forge"] != {"value": "gitlab", "host": "git.example.com", "line": 8, "valid": True}:
            failures.append("state: Forge row with host")
    return failures
