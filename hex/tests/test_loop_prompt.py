"""Structural tests for the goal-loop run rules (hex-loop assets/goal-prompt.md)."""
import re
from pathlib import Path

import pytest

from test_loop_text import banned_hits

HEX = Path(__file__).resolve().parents[1]
PROMPT = HEX / "hex-loop" / "assets" / "goal-prompt.md"
TRACKS = HEX / "hex-core" / "references" / "tracks.md"


@pytest.fixture(scope="module")
def text():
    return PROMPT.read_text(encoding="utf-8")


def rule(text, n):
    m = re.search(r"^%d\. (.*?)(?=^\d+\. |\Z)" % n, text, re.S | re.M)
    assert m, "rule %d missing" % n
    return m.group(1)


def has(body, pattern):
    return re.search(pattern, body, re.I | re.S) is not None


def test_rule_numbering(text):
    nums = [int(n) for n in re.findall(r"^(\d+)\. \*\*", text, re.M)]
    assert nums == list(range(1, 12))


def test_rule1_levels_and_link(text):
    r = rule(text, 1)
    assert has(r, r"three levels")
    assert has(r, r"leaf worker")
    assert has(r, r"protects `\.git`") and has(r, r"two levels")
    assert has(r, r"tracks\.md.{0,30}#levels")
    assert has(r, r"only you merge")


def test_rule4_program_plan(text):
    r = rule(text, 4)
    assert has(r, r"tracks\.md#program-plans")
    assert has(r, r"own 3 review calls")


def test_rule5_brief_contents(text):
    r = rule(text, 5)
    for pat in [r"track plan path", r"Width: <n>", r"reserved\s+ADR numbers", r"files the\s+track may write",
                r"bans any command outside the permissions it carries",
                r"once per wave", r"tracks\.md#shared-files", r"INDEX\.md"]:
        assert has(r, pat), pat


def test_rule7_no_foreground(text):
    r = rule(text, 7)
    assert not has(text, r"foreground")
    assert has(r, r"non-track sub-agent")
    assert has(r, r"Where you can schedule a\s+wake")
    assert has(r, r"none: human must resume")
    assert has(r, r"tracks\.md#waiting")
    assert has(r, r'goal pause <goal file> --wake "tracks <ids>; fallback <UTC time>"')


def test_rule8_width_gates(text):
    r = rule(text, 8)
    assert has(r, r"tracks\.md#width") and has(r, r"tracks\.md#gates")
    assert has(r, r"no gate per merge")


def test_rule11_all_parked_pause(text):
    r = rule(text, 11)
    assert has(r, r'--wake "decisions: <list>; none: human must resume"')
    assert has(r, r"references/queue\.md")
    assert has(r, r"Record every decision")
    # Must match queue.md § Pausing, not only "every track parked".
    assert has(r, r"parked or blocked\s+on a human act")


def slug(h):
    return re.sub(r"[^a-z0-9 -]", "", h.lower()).replace(" ", "-")


def test_link_targets_resolve(text):
    links = re.findall(r"\]\(([^)\s]+)\)", text)
    assert links
    for link in links:
        path, _, frag = link.partition("#")
        target = (PROMPT.parent / path).resolve()
        assert target.is_file(), link
        if frag:
            heads = {slug(h) for h in re.findall(r"^#+ (.+)$", target.read_text(encoding="utf-8"), re.M)}
            assert frag in heads, link


def test_no_banned_verbs(text):
    assert banned_hits(text) == []


def test_rule2_and_10_bind_the_snapshot(text):
    r = rule(text, 2)
    assert has(r, r"snapshot of § Permissions") and has(r, r"change no client setting")
    assert has(r, r"never ask for a restart") and has(r, r"as this paste has you\s+commit it is the snapshot")
    assert has(rule(text, 10), r"An edit of\s+§ Permissions after the start grants nothing")
    assert "goal needs" not in text
