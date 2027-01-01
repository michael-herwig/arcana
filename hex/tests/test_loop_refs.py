"""Structural tests for the autonomy text in hex-core references and the DESIGN amendment."""
import re
from pathlib import Path

import pytest
from test_loop_text import banned_hits

HEX = Path(__file__).resolve().parents[1]
REFS = HEX / "hex-core" / "references"
FILES = {n: REFS / (n + ".md") for n in ("protocol", "queue", "memory", "checklist", "tracks")}
DESIGN = HEX / "DESIGN.md"


def norm(path):
    return re.sub(r"\s+", " ", path.read_text(encoding="utf-8"))


def section(path, name):
    m = re.search(r"^## %s\n(.*?)(?=^## |\Z)" % re.escape(name), path.read_text(encoding="utf-8"), re.S | re.M)
    assert m, "missing section " + name
    return re.sub(r"\s+", " ", m.group(1))


def has(body, *patterns):
    for p in patterns:
        assert re.search(p, body, re.I), "missing: " + p


def test_protocol_worker_coordination():
    has(section(FILES["protocol"], "Worker coordination"), r"\*\*Two orchestration levels\*\*",
        r"goal loop adds one level above", r"\]\(tracks\.md#levels\)")


def test_protocol_handoff_plans_ambiguous():
    has(section(FILES["protocol"], "Handoff contract"), r"`PLANS-AMBIGUOUS`", r"brief named the plan",
        r"report only")


def test_protocol_upkeep_defers_rows_in_loop():
    has(section(FILES["protocol"], "Upkeep step"), r"inside a goal loop", r"`hex\.md`", r"`INDEX\.md`",
        r"track report", r"the meta applies")


def test_protocol_load_map():
    t = norm(FILES["protocol"])
    has(t, r"\[`tracks\.md`\]\(tracks\.md\)", r"\[`queue\.md`\]\(queue\.md\)", r"`/hex-loop`",
        r"track inside a goal loop")


def test_queue_interim_rule():
    t = norm(FILES["queue"])
    has(t, r"one-way", r"proceeds on its recommendation", r"only the acts that stay human wait",
        r"`Decisions:`", r"`<decision-slug> parked`", r"the question", r"the options", r"the recommendation",
        r"what it blocks", r"final report",
        r"where no track runs", r"handoff of the mode run", r"every live track is `parked` or `blocked`",
        r"no worker is live", r"goal pause <goal file> --wake \"decisions: <list>; none: human must resume\"",
        r"prints the decisions", r"single gate", r"open questions", r"`adr_0032`", r"\]\(tracks\.md")


def test_memory_version_control_row():
    body = section(FILES["memory"], "Version control")
    row = [ln for ln in body.splitlines() if "hex/tracks/" in ln]
    assert row and "<git common dir>/hex/tracks/" in row[0] and "outside the repo" in row[0]
    assert "tracks.md#levels" in row[0]


def test_checklist_open_decision_item():
    assert "work resting on an open decision" in norm(FILES["checklist"]).lower()


def test_no_banned_strings():
    for name, p in FILES.items():
        assert banned_hits(p.read_text(encoding="utf-8")) == [], name


# --- constitution amendment (adr_0032 Constitution text (b)) -------------------------------

NEW = ("Two levels: orchestrator and leaf workers, which never spawn; a goal loop adds one above "
       "(`protocol.md`). Workers return structured results; the orchestrator synthesises.")
OLD_A = "Two levels: orchestrator and leaf workers, which never"
ADR_BULLET = "`adr_0032`: three orchestration levels in goal loops"


@pytest.fixture(scope="module")
def design():
    return DESIGN.read_text(encoding="utf-8")


def test_design_two_levels_amended(design):
    lines = design.splitlines()
    idx = [i for i, ln in enumerate(lines) if ln.strip().startswith("Two levels:")]
    assert len(idx) == 1
    assert lines[idx[0]].strip() + " " + lines[idx[0] + 1].strip() == NEW
    assert design.count(OLD_A) == 1  # only inside the new sentence
    assert "spawn. Workers return structured results" not in design


def test_design_replaced_entry_removed(design):
    assert ADR_BULLET not in design
    tail = design.split("## Replaced, not yet shipped", 1)[1]
    for adr in ("`adr_0029`, `adr_0033`", "`adr_0030`", "`adr_0031`"):  # shipped with T8
        assert "- " + adr not in tail


def test_design_word_cap(design):
    assert len(design.split()) <= 5000  # kb lint counts the same way (`hex kb lint`)
