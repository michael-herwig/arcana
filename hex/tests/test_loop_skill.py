"""Structural checks for hex-loop/SKILL.md: program-plan row, levels link, budgets."""
import re
from pathlib import Path

import pytest

from test_loop_text import banned_hits

ROOT = Path(__file__).resolve().parents[2]
SKILL = ROOT / "hex" / "hex-loop" / "SKILL.md"
TRACKS = "../hex-core/references/tracks.md"


@pytest.fixture(scope="module")
def text():
    return SKILL.read_text(encoding="utf-8")


def test_source_table_has_program_plan_row(text):
    rows = [l for l in text.splitlines() if l.startswith("|") and "# Program plan:" in l]
    assert len(rows) == 1
    row = rows[0]
    assert TRACKS + "#program-plans" in row
    assert "/hex-plan" in row and "/hex-execute" in row
    assert "track orchestrator" in row
    assert "landed on the goal branch" in row


def test_prompt_section_links_levels(text):
    sec = text.split("## The prompt", 1)[1].split("\n## ", 1)[0]
    assert TRACKS + "#levels" in sec
    assert ".git" in sec and "client limit" in sec
    assert "allow rule" not in text.split("## The permission question", 1)[1].split("\n## ", 1)[0]


def test_tracks_anchors_exist():
    tracks = (SKILL.parent.parent / "hex-core" / "references" / "tracks.md").read_text()
    heads = {re.sub(r"[^a-z0-9 -]", "", h.lower()).replace(" ", "-")
             for h in re.findall(r"^## (.+)$", tracks, re.M)}
    assert {"program-plans", "levels"} <= heads


def test_description_short(text):
    fm = text.split("---")[1]
    m = re.search(r"^description:\s*(.+?)(?=^\w[\w-]*:|\Z)", fm, re.M | re.S)
    assert m and len(m.group(1).strip().strip('"')) <= 300


def test_program_plan_heading_listed(text):
    assert "`# Program plan:`" in text.split("## Argument syntax", 1)[1]


def test_spawn_depth_record_matches_tracks():
    rec = (ROOT / ".agents" / "research" / "hex-spawn-depth-2026-12.md").read_text(encoding="utf-8")
    last = [l for l in rec.strip().splitlines() if l.strip()][-3:]
    assert [l.split(":")[0] for l in last] == [
        "depth value for three levels",
        "track reports writable without a prompt",
        "message-resume and stop tools in headless sessions",
    ]
    depth = last[0].rsplit(":", 1)[1].strip()
    tracks = (SKILL.parent.parent / "hex-core" / "references" / "tracks.md").read_text(encoding="utf-8")
    assert "CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH=" + depth in tracks


def test_no_budget_finding(hex_run):
    _, data, _, err = hex_run("--root", ROOT, "kb", "lint", "--strict-budgets", "--json")
    assert data is not None, err
    hits = [m for m in data["errors"] + data["warnings"]
            if "hex-loop" in str(m.get("file", "")) or "hex-loop" in str(m.get("path", ""))]
    assert not hits, hits


def test_no_banned_strings(text):
    assert banned_hits(text) == []
