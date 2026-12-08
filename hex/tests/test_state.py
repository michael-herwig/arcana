from pathlib import Path

import pytest


MEMORY = """# hex — swarm memory

## Pointers

- Verification: `CLAUDE.md` › "Verification".
- Plan / ADR conventions: `CLAUDE.md` › "Spec" — plans `docs/plans/`, ADRs
  `docs/adr/` (MADR), research `docs/research/`.
- Discussions home: `talk/` (default convention).
- Goals: `work/goals/`
- Retro: `.agents/retro/`; owner /hex-retro.
- Worktrees: default `.agents/worktrees/`.
- Constitution: `docs/constitution.md`
- Forge: github ghe.example.com
- Full suite: `ci.yml` job `test`
- Federation: `mirror` → `../mirror`

## Preferences

- Limits: max-workers 4.

## Memory

- **Active plan:** `plans/a.md` (2026-11-27)
- Active plan: `plans/b.md`
"""

PLAN = """# Plan: x

## Status

- State:   {state}      <!-- planning → plan-approved -->
- Tier:    high
- Next:    /hex-execute docs/plans/a.md

## Parallelization

| Pipeline | Scope | Expected Files | Wave | Depends on | Marks | Status |
|----------|-------|----------------|------|------------|-------|--------|
| P1 | C-001 | `a.py` | 1 | — | | merged |
| P2 | C-002 | `b.py` | 2 | P1 | hard | failed |
"""


def put(root, rel, text):
    p = Path(root) / rel
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_text(text, encoding="utf-8")
    return p


@pytest.fixture
def project(repo):
    put(repo.path, ".agents/memory/hex.md", MEMORY)
    return repo


def test_status_cli_json(project, hex_run):
    code, data, _, _ = hex_run("--root", project.path, "status", "--json")
    assert code == 0 and data["command"] == "status" and data["memory"] == ".agents/memory/hex.md"


REAL_ROW = ('## Pointers\n\n- Plan / ADR conventions: `CLAUDE.md` › "Spec / plan / ADR conventions" —\n'
            '  plans `.agents/plans/`, ADRs `.agents/adrs/` (MADR),\n  research `.agents/research/`.\n')


# --- status --dossier (the /hex-architect fast path) ---------------------------------

OK_STATE = "handed-off → architect"
FIX_FREE = "Fix: re-run with the corrected path if this was meant as a dossier."
SAFE_TAIL = "a discussion is fast-path input only at 'handed-off → architect'."


def symlink_or_skip(link, target):
    try:
        link.symlink_to(target)
    except OSError:
        pytest.skip("symlinks unavailable")


def research_artifact(project, rel, title="Research: Foo", expires="2027-02-28", style="bold"):
    field = {"bold": "**Expires:** %s", "bullet": "- Expires: %s", "plain": "Expires: %s"}[style] % expires
    put(project.path, rel, "# %s\n\n## Metadata\n\n**Triggered by:** a thing\n**Domain:** cli\n%s\n" % (title, field))
