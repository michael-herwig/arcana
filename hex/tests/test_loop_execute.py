"""Structural tests for the goal-loop text of hex-execute and hex-plan (t6a/P3.1)."""
import re
from pathlib import Path

from test_loop_text import banned_hits

HEX = Path(__file__).resolve().parents[1]
EXECUTE = HEX / "hex-execute" / "SKILL.md"
PLAN = HEX / "hex-plan" / "SKILL.md"


def read(p):
    return p.read_text(encoding="utf-8")


def execute_loop_section():
    m = re.search(r"^## Inside a goal loop\n(.*?)(?=^## |\Z)", read(EXECUTE), re.S | re.M)
    assert m, "hex-execute lacks '## Inside a goal loop'"
    return m.group(1)


def test_width_from_brief():
    body = execute_loop_section()
    assert "`Width:`" in body and "share" in body
    assert "tracks.md#width" in body


def test_undecided_question_parks_per_queue():
    body = execute_loop_section()
    assert re.search(r"undecided", body, re.I) and "parked" in body
    assert "Independent steps continue" in body
    assert "../hex-core/references/queue.md" in body


def test_infeasible_step_blocks_track():
    body = execute_loop_section()
    assert "Next action: meta: re-plan" in body and "tracks.md#track-report" in body


def test_gates_per_track_plan():
    assert "tracks.md#gates" in execute_loop_section()


def test_upkeep_goes_to_report():
    body = execute_loop_section()
    assert "hex.md" in body and "INDEX.md" in body
    assert "tracks.md#shared-files" in body


def test_report_before_turn_end_including_waiting():
    body = execute_loop_section()
    assert "tracks.md#track-report" in body
    assert "`State: waiting`" in body and "workers" in body
    assert "tracks.md#waiting" in body


def test_explicit_plan_path_token_is_report_only():
    body = execute_loop_section()
    assert "PLANS-AMBIGUOUS" in body and "report only" in body


def test_plan_status_program_line():
    text = read(PLAN)
    assert "- Program: <path> · Track: <id>" in text
    assert "tracks.md#program-plans" in text
    status = text.index("**Status block.**")
    assert status < text.index("- Program: <path>") < text.index("**Before the handoff**")


def test_no_banned_verbs():
    for p in (EXECUTE, PLAN):
        assert banned_hits(read(p)) == [], p.name


def test_kb_lint_strict_budgets_clean(hex_run):
    _, out, _, err = hex_run("--root", HEX.parent, "kb", "lint", "--strict-budgets", "--json")
    assert out is not None, err
    bad = [e for e in out["errors"] + out["warnings"]
           if any(k in str(e.get("file", "")) for k in ("hex-execute", "hex-plan"))]
    assert bad == []
