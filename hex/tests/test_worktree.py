"""Tests for the spine's worktree verb: names, the contract-wave graph, add, commit, merge-order, reap, the CLI."""
from pathlib import Path

import pytest


MEMORY = """# hex - swarm memory

## Pointers

- Worktrees: default `.agents/worktrees/`.
"""

PLAN = """# Plan: Demo

## Status

- State:   executing

## Parallelization

| Pipeline | Scope | Expected Files | Wave | Depends on | Marks | Status |
|----------|-------|----------------|------|------------|-------|--------|
| P1 | one. Covers C-001 | `src/p1/` | 1 | — | | pending |
| P2 | two. Covers C-002 | `src/p2.py`, `src/p2b.py` | 1 | — | | pending |
| P3 | three. Covers C-003 | `src/p3/*.py` | 2 | P1 | | pending |

**Critical path:** P1 → P3

## Implementation Steps

### Contract wave

- [ ] **Stubs:** stub every public item
  with a second description line.
  - Files: `src/lib.py`,
    `src/api.py`
    `src/types.py`
  - Public API: exactly the signatures
- [ ] **Contract tests:** pin the contracts.
  - Files: `tests/test_contract.py`
  - Covers: C-001, C-002, S-001

Check: `pytest --collect-only -q` compiles.

### Pipeline steps

- [ ] **Step P1.1:** first
  - Files: `src/p1/a.py`
  - Covers: C-001
- [ ] **Step P1.2:** second
  - Files: `src/p1/b.py`
- [ ] **Step P2.1:** only
  - Files: `src/p2.py`
- [ ] **Step P3.1:** third
  - Files: `src/p3/x.py`

### Integration and review

- [ ] gate
"""

NOWAVE = PLAN.split("### Contract wave")[0] + "### Pipeline steps\n\n- [ ] **Step P1.1:** first\n  - Files: `src/p1/a.py`\n"

PLAN_REL = ".agents/plans/plan_demo.md"
WAVE_FILES = ["src/lib.py", "src/api.py", "src/types.py", "tests/test_contract.py"]


@pytest.fixture
def proj(repo):
    repo.write(".agents/memory/hex.md", MEMORY)
    repo.write(PLAN_REL, PLAN)
    repo.git("add", "-A")
    repo.git("commit", "-q", "--no-verify", "-m", "chore: plan")
    return repo


# --- names -----------------------------------------------------------------------


# --- graph -----------------------------------------------------------------------


# --- add -------------------------------------------------------------------------


# --- commit ----------------------------------------------------------------------


# --- merge-order -----------------------------------------------------------------


# --- reap ------------------------------------------------------------------------


# --- CLI -------------------------------------------------------------------------

def test_cli_add_commit_merge_order_reap(proj, hex_run):
    root = str(proj.path)
    rc, data, _, err = hex_run("--root", root, "worktree", "add", PLAN_REL, "wave", "--json")
    assert rc == 0 and data["ok"] and data["command"] == "worktree add", (data, err)
    wt = data["path"]
    for rel in WAVE_FILES:
        p = Path(wt) / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text("x\n", encoding="utf-8")
    rc, data, _, _ = hex_run("--root", root, "worktree", "commit", "--worktree", wt, "-m", "feat: stubs",
                             "--step", "wave", "--json", "--", *WAVE_FILES)
    assert rc == 0 and data["ok"] and data["step"] == "wave", data
    # a path that starts with a dash after `--` is a path, not an option
    rc, data, _, _ = hex_run("--root", root, "worktree", "commit", "--worktree", wt, "-m", "m", "--json",
                             "--", "-weird.txt")
    assert rc == 1 and not data["ok"] and "-weird.txt" in data["error"]
    rc, data, _, _ = hex_run("--root", root, "worktree", "commit", "--worktree", wt, "-m", "m", "--json")
    assert rc == 1 and "no path" in data["error"]
    rc, data, text, _ = hex_run("--root", root, "worktree", "merge-order", PLAN_REL)
    assert rc == 0 and "wave hex/plan-demo--wave ready" in text
    assert "P1 hex/plan-demo--p1 missing" in text
    assert "git merge --no-ff --no-verify hex/plan-demo--wave" in text
    rc, data, _, _ = hex_run("--root", root, "worktree", "merge-order", PLAN_REL, "--json")
    assert rc == 0 and data["order"] == ["wave", "P1", "P2", "P3"]
    rc, data, _, _ = hex_run("--root", root, "worktree", "reap", "--json")
    assert rc == 0 and data["removed"] == [] and data["kept"][0]["reason"] == "not merged"
    rc, data, _, _ = hex_run("--root", root, "worktree", "add", PLAN_REL, "P9", "--json")
    assert rc == 1 and "unknown pipeline" in data["error"]
