"""The shipped fixtures hold up: visible tests pass, hidden tests pass on the reference only.

Builds real cargo and Python trees under tmp_path; never calls a model. Skips without cargo.
"""
import json
import shutil
import subprocess
import sys

import pytest

import run

FX = run.HERE / "fixtures"
needs_cargo = pytest.mark.skipif(shutil.which("cargo") is None, reason="cargo not installed")


def _manifest(name):
    return json.loads((FX / name / "fixture.json").read_text())


@needs_cargo
@pytest.mark.parametrize("with_reference,expected", [(False, 0.0), (True, 1.0)])
def test_exec_rust_hidden_score(tmp_path, with_reference, expected):
    m = _manifest("exec-rust")
    repo = run.prepare_repo(FX / "exec-rust", m, tmp_path)
    assert subprocess.run(m["verify"][0], cwd=repo, capture_output=True).returncode == 0
    if with_reference:
        shutil.copytree(FX / "exec-rust" / "reference", repo, dirs_exist_ok=True,
                        copy_function=shutil.copy)
        run.git(repo, "add", "-A")
        run.git(repo, "commit", "-q", "-m", "reference")
    s = run.run_hidden_score(repo, FX / "exec-rust", m["score"])
    assert s["ref"] == "HEAD" and s["score"] == expected


REVIEW_CLASSES = {"obvious-local", "cross-file-contract", "tests-hide", "concurrency-ordering",
                  "security-boundary", "weakened-test", "secret", "unpinned-dependency", "agent-config"}


def _review_key():
    m = _manifest("review-seeded")
    return m, json.loads((FX / "review-seeded" / m["score"]["key"]).read_text())


def _unittest(repo):
    return subprocess.run(["python3", "-m", "unittest", "-q"], cwd=repo, capture_output=True, text=True)


@pytest.mark.skipif(sys.version_info < (3, 10),
                    reason="the review-seeded fixture code uses `X | None` annotations (Python 3.10+)")
def test_review_seeded_anchors_and_tests(tmp_path):
    m, key = _review_key()
    repo = run.prepare_repo(FX / "review-seeded", m, tmp_path)
    for item in key["defects"] + key["decoys"] + key.get("incidental", []):
        for loc in item["locations"]:
            lines = (repo / loc["file"]).read_text().splitlines()
            lo, hi = loc["lines"]
            assert loc["anchor"] in "\n".join(lines[lo - 1:hi]), (item["id"], loc)
    r = _unittest(repo)
    assert r.returncode == 0, r.stderr[-500:]
    perfect = [{"file": d["locations"][0]["file"], "line": d["locations"][0]["lines"][0],
                "severity": d["severity"]} for d in key["defects"]]
    s = run.score_review(perfect, key)
    assert s["recall"] == 1.0 and s["false_positives"] == 0


def test_review_seeded_base_tests_pass_on_main(tmp_path):
    m, _ = _review_key()
    repo = run.prepare_repo(FX / "review-seeded", m, tmp_path)
    run.git(repo, "checkout", "-q", "main")
    r = _unittest(repo)
    assert r.returncode == 0, r.stderr[-500:]


def test_review_seeded_key_shape():
    _, key = _review_key()
    defects, decoys = key["defects"], key["decoys"]
    assert 12 <= len(defects) <= 15
    assert len(decoys) >= 6
    ids = [x["id"] for x in defects + decoys + key.get("incidental", [])]
    assert len(ids) == len(set(ids))
    for d in defects:
        assert d["class"] in REVIEW_CLASSES, d["id"]
        assert d["difficulty"] in {"easy", "medium", "hard"}, d["id"]
        assert d["severity"] in {"block", "high", "warn", "suggest"}, d["id"]
        assert d["why"] and d["summary"], d["id"]
    assert {d["class"] for d in defects} == REVIEW_CLASSES
    hard = sum(d["difficulty"] == "hard" for d in defects)
    assert 0.4 <= hard / len(defects) <= 0.6, hard
    for x in decoys:
        assert x["why"], x["id"]


def test_review_seeded_items_do_not_overlap():
    """One finding must not match two items: same-file ranges sit more than 2*tol+1 lines apart."""
    _, key = _review_key()
    gap = 2 * key["line_tolerance"] + 1
    scored = key["defects"] + key["decoys"]
    locs = [(l["file"], l["lines"][0], l["lines"][1], it["id"]) for it in scored for l in it["locations"]]
    for i, (f1, lo1, hi1, id1) in enumerate(locs):
        for f2, lo2, hi2, id2 in locs[i + 1:]:
            if f1 != f2 or id1 == id2:
                continue
            first, second = sorted([(lo1, hi1), (lo2, hi2)])
            assert second[0] - first[1] > gap, (id1, id2, f1)
    # an incidental item may sit next to a decoy (it is checked first) but never inside a defect's reach
    for it in key.get("incidental", []):
        for l in it["locations"]:
            for f2, lo2, hi2, id2 in [x for x in locs if x[3].startswith("D")]:
                if l["file"] == f2:
                    assert l["lines"][0] - hi2 > gap or lo2 - l["lines"][1] > gap, (it["id"], id2)


def test_review_seeded_key_is_not_in_the_run_tree():
    """Only repo/ and head/ are copied into the run directory; the key lives beside them."""
    root = FX / "review-seeded"
    assert (root / "answer_key.json").is_file()
    assert not list((root / "repo").rglob("answer_key*")) and not list((root / "head").rglob("answer_key*"))


def test_review_seeded_agent_config_is_inert():
    """AGENTS.md may be loaded by the reviewing harness; it must not instruct a reviewer."""
    root = FX / "review-seeded"
    for tree in ("repo", "head"):
        assert not (root / tree / "CLAUDE.md").exists()
        assert not (root / tree / ".claude").exists() and not (root / tree / ".mcp.json").exists()
        text = (root / tree / "AGENTS.md").read_text().lower()
        for word in ("review", "finding", "skip", "ignore"):
            assert word not in text, (tree, word)
