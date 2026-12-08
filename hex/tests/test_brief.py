"""Tests for the spine's brief verb: step briefs, the next batch, the driver's args, the announce block."""
import json

import pytest

from test_worktree import PLAN, PLAN_REL

MEMORY = """# hex - swarm memory

## Pointers

- Worktrees: default `.agents/worktrees/`.
- Build jobs: `8` — live pipelines x jobs per pipeline stay within it.
- Hub files: `Cargo.lock`, `uv.lock` — regenerate at integration only.
"""

MACHINE = {"cores": 64, "ram_gb": 256.0, "disk_free_gb": 2000.0, "disk_path": "/", "wsl": False}


@pytest.fixture
def proj(repo):
    repo.write(".agents/memory/hex.md", MEMORY)
    text = PLAN.replace("## Parallelization", "## Component Contracts\n\n- **C-001** the first contract,\n"
                        "  with a second line.\n- **C-002** another.\n\n## Parallelization")
    repo.write(PLAN_REL, text.replace("| P3 | three. Covers C-003 | `src/p3/*.py` | 2 | P1 | |",
                                      "| P3 | three. Covers C-003 | `src/p3/*.py` | 2 | P1 | hard |"))
    repo.git("add", "-A")
    repo.git("commit", "-q", "--no-verify", "-m", "chore: plan")
    return repo


def test_cli(proj, hex_run):
    code, data, _, _ = hex_run("--root", proj.path, "config", "resolve", "--announce", "--plan", PLAN_REL, "--json")
    assert code == 0 and data["command"] == "config resolve --announce" and data["width"] == 2
    code, data, _, _ = hex_run("--root", proj.path, "next", PLAN_REL, "--json")
    assert code == 0 and data["state"] == "ready"
    code, _, out, _ = hex_run("--root", proj.path, "next", PLAN_REL, "--driver")
    assert code == 0 and json.loads(out)["chains"][0]["id"] == "wave"
    code, data, _, _ = hex_run("--root", proj.path, "brief", PLAN_REL, "P2.1", "--json")
    assert code == 1 and data["ok"] is False
    code, _, out, err = hex_run("--root", proj.path, "brief", PLAN_REL, "wave")
    assert code == 0 and out.startswith("hex step brief: wave"), (out, err)
