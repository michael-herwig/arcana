"""Tests for the spine's plan verb: lint checks, State transitions, the args graph, the CLI."""
import json



PLAN = """# Plan: x

## Status

- State:   executing      <!-- planning → plan-approved → executing → review → done -->

| Pipeline | Scope | Expected Files | Wave | Depends on | Marks | Status |
|----------|-------|----------------|------|------------|-------|--------|
| P1 | C-001 | `a.py` | 1 | — | | merged |
| P2 | C-002 | `b.py` | 1 | — | | pending |
| P3 | C-003 | `c.py` | 2 | P1, P2 | | pending |

**Critical path:** P1 → P3

- [x] **Step P1.1:** first
  - Files: `a.py`
- [ ] **Step P3.1:** third
  - Files: `c.py`
  - Covers: C-003
"""

FED = """# Plan: fed

- State:   review

| Pipeline | Repo | Scope | Expected Files | Wave | Depends on | Marks | Status |
|---|---|---|---|---|---|---|---|
| P1 | `.` | C-1 | `a.py` | 1 | — | | merged |
| P2 | lib | C-2 | `a.py` | 1 | — | | merged |

**Critical path:** P1
"""


def put(root, rel, text):
    p = root / rel
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_text(text, encoding="utf-8")
    return p


def row(text, old, new):
    assert old in text
    return text.replace(old, new)


# --- transitions -------------------------------------------------------------

LEGAL = [("planning", "plan-approved"), ("plan-approved", "executing"), ("executing", "review"),
         ("review", "executing"), ("review", "done"), ("landing", "done")]


def fed(text, frm):
    return text.replace("- State:   review", "- State:   " + frm)


# --- args --------------------------------------------------------------------


# --- CLI ---------------------------------------------------------------------

def test_cli_json_is_one_object(tmp_path, hex_run):
    put(tmp_path, ".agents/plans/x.md", PLAN)
    for argv in (["plan", "lint"], ["plan", "args", ".agents/plans/x.md"],
                 ["plan", "transition", ".agents/plans/x.md", "review"]):
        code, data, out, _ = hex_run("--root", tmp_path, *argv, "--json")
        assert code == 0 and data["ok"] is True and data["command"] == " ".join(argv[:2])
        assert out.count("\n") > 1 and json.loads(out) == data
    assert "State:   review" in (tmp_path / ".agents/plans/x.md").read_text()


def test_cli_exit_codes_and_text(tmp_path, hex_run):
    put(tmp_path, ".agents/plans/x.md", PLAN.replace("`b.py`", "`a.py`"))
    code, data, out, _ = hex_run("--root", tmp_path, "plan", "lint", "--json")
    assert code == 1 and data["ok"] is False
    code, _, out, _ = hex_run("--root", tmp_path, "plan", "lint")
    assert code == 1 and "plan-disjoint" in out
    code, _, out, _ = hex_run("--root", tmp_path, "plan", "transition", ".agents/plans/x.md", "done")
    assert code == 1 and "refused" in out
    code, _, out, _ = hex_run("--root", tmp_path, "plan", "args", ".agents/plans/x.md")
    assert code == 0 and "critical path: P1 -> P3" in out
    assert hex_run("--root", tmp_path, "plan", "transition", ".agents/plans/x.md")[0] == 2
    cyc = PLAN.replace("`b.py` | 1 | — |", "`b.py` | 1 | P3 |")
    put(tmp_path, ".agents/plans/y.md", cyc)
    code, data, _, _ = hex_run("--root", tmp_path, "plan", "args", ".agents/plans/y.md", "--json")
    assert code == 1 and data["ok"] is False


FEDERATED = """# Plan: x

## Status

- State:   plan-approved

| Pipeline | Repo | Scope | Expected Files | Wave | Depends on | Marks | Status |
|----------|------|-------|----------------|------|------------|-------|--------|
| P1 | . | C-001 | `a.py` | 1 | — | | pending |
| P2 | other | C-002 | `b.py` | 1 | — | | pending |

**Critical path:** P1
"""


# --- commit: the hex artifacts a finished execute leaves behind ------------------

PLAN_PATH = ".agents/plans/x.md"
MEMORY_PATH = ".agents/memory/hex.md"


def feature_with_plan(repo, plan_text=PLAN, memory=True):
    """A tracked plan (and hex.md) on branch `feat`."""
    files = {PLAN_PATH: plan_text}
    if memory:
        files[MEMORY_PATH] = "# hex\n\n## Memory\n\n- Active plan: x\n"
    repo.commit(files, "docs: plan")
    repo.git("switch", "-q", "-c", "feat")


def test_commit_cli(repo, hex_run):
    feature_with_plan(repo)
    (repo.path / PLAN_PATH).write_text(PLAN.replace("executing", "review"), encoding="utf-8")
    code, data, out, _ = hex_run("--root", repo.path, "plan", "commit", PLAN_PATH, "--json", cwd=repo.path)
    assert code == 0 and data["command"] == "plan commit" and data["committed"] == [PLAN_PATH]
    repo.git("switch", "-q", "main")
    (repo.path / PLAN_PATH).write_text(PLAN, encoding="utf-8")
    code, data, _, _ = hex_run("--root", repo.path, "plan", "commit", PLAN_PATH, "--json", cwd=repo.path)
    assert code == 1 and not data["ok"]
