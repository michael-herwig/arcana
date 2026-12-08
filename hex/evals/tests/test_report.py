import json

import pytest

import report


def rec(commit, cost, wall, batch="b", started="2026-01-01T00:00:00Z", measured=True, tier="decision-grade",
        score=0.5):
    return {"case": "c", "commit": commit, "batch_id": batch, "tier": tier, "started_at": started,
            "measured": measured, "cost_usd": cost, "wall_s": wall, "num_turns": 3,
            "tokens": {"input": 1, "output": 2}, "score": {"type": "hidden-tests", "score": score},
            "derived": {"sleep_poll_calls": {"sleep": 1, "poll": 2},
                        "adversary": {"attempts": 2, "available": 1},
                        "gate_time_share": {"value": 0.3}}}


def test_metrics_and_range():
    m = report.metrics(rec("a", 2.0, 10))
    assert m["tokens"] == 3 and m["sleep+poll"] == 3 and m["score"] == 0.5
    assert report.rng([3, None, 1, 2]) == (1, 2, 3) and report.rng([None]) is None
    assert report.overlap((1, 2, 3), (3, 4, 5)) and not report.overlap((1, 2, 3), (4, 5, 6))


def test_metrics_new_derived_counts():
    r = rec("a", 1.0, 10)
    r["derived"].update({"full_gate_runs": {"value": 4}, "review_calls": {"value": 7},
                         "fix_rounds": {"value": 2}, "subagents": {"value": 9},
                         "workflow_agents": {"value": 3}, "agents_total": {"value": 12}})
    m = report.metrics(r)
    assert (m["full_gate_runs"], m["review_calls"], m["fix_rounds"], m["subagents"]) == (4, 7, 2, 9)
    assert (m["workflow_agents"], m["agents_total"]) == (3, 12)
    empty = report.metrics({"derived": {"review_calls": {"value": None, "not_derivable": "x"}}})
    assert empty["review_calls"] is None and empty["fix_rounds"] is None
    assert {"full_gate_runs", "review_calls", "fix_rounds", "subagents", "workflow_agents",
            "agents_total"} <= set(report.METRIC_NAMES)


def test_paired_diffs_skip_unpaired():
    rs = [rec("aaa", 1, 10, started="2026-01-01T00:00:01Z"), rec("bbb", 3, 14, started="2026-01-01T00:00:02Z"),
          rec("aaa", 2, 10, started="2026-01-01T00:00:03Z"),  # B missing (not measured)
          rec("bbb", 9, 9, started="2026-01-01T00:00:04Z", measured=False),
          rec("aaa", 2, 20, started="2026-01-01T00:00:05Z"), rec("bbb", 6, 22, started="2026-01-01T00:00:06Z")]
    assert report.paired_diffs(rs, "aaa", "bbb", "cost_usd") == [2, 4]


def test_cli_group_and_compare(tmp_path, capsys):
    p = tmp_path / "r.jsonl"
    rs = [rec("aaaaaaa1", 1, 10), rec("bbbbbbb1", 3, 14, started="2026-01-01T00:00:01Z"),
          rec("aaaaaaa1", 9, 9, measured=False)]
    p.write_text("\n".join(json.dumps(r) for r in rs))
    report.main([str(p)])
    out = capsys.readouterr().out
    assert "1 non-measured excluded" in out and "indicative only" in out
    report.main([str(p), "--compare", "aaaa", "bbbb"])
    out = capsys.readouterr().out
    assert "do not overlap" in out and "paired cost_usd" in out and "mean=2" in out


# ---- new review metrics and the offline union
KEY = {"line_tolerance": 1, "defects": [
    {"id": "D1", "severity": "block", "difficulty": "easy", "locations": [{"file": "a.py", "lines": [1, 1]}]},
    {"id": "D2", "severity": "high", "difficulty": "hard", "locations": [{"file": "b.py", "lines": [1, 1]}]}]}


def fnd(file, sev="high"):
    return {"file": file, "line": 1, "severity": sev, "kind": "k", "summary": "s"}


def review_rec(case, run_id, findings, started, sha="sha1", measured=True, with_list=True, tier=None,
               index=None):
    import run
    score = run.score_review(findings, KEY)
    if not with_list:
        del score["findings_list"]
    r = {"case": case, "run_id": run_id, "commit": "abc", "started_at": started, "measured": measured,
         "fixture": {"name": "fx", "sha256": sha}, "score": score, "cost_usd": None,
         "cost_note": "not counted: Codex subscription quota", "tier": tier}
    if index is not None:
        r["run_index"] = index
    return r


def test_metrics_new_review_fields():
    m = report.metrics(review_rec("c", "1", [fnd("a.py", "block"), fnd("q.py", "suggest")], "t"))
    assert m["recall_easy"] == 1.0 and m["recall_hard"] == 0.0 and m["recall_medium"] is None
    assert m["precision_warn"] == 1.0 and m["unmatched_suggest"] == 1 and m["decoy_hits"] == 0
    assert m["severity_agree"] == 1.0 and m["cost_usd"] is None
    empty = report.metrics({})
    assert empty["recall_easy"] is None and empty["decoy_hits"] is None
    assert {"recall_easy", "recall_medium", "recall_hard", "severity_agree"} <= set(report.METRIC_NAMES)


def test_group_header_cost_not_counted(tmp_path, capsys):
    p = tmp_path / "r.jsonl"
    p.write_text(json.dumps(review_rec("nox", "1", [], "t")))
    report.main([str(p)])
    assert "(cost: not counted)" in capsys.readouterr().out


@pytest.fixture
def fixtures(tmp_path):
    d = tmp_path / "fixtures" / "fx"
    d.mkdir(parents=True)
    (d / "answer_key.json").write_text(json.dumps(KEY))
    (d / "x.txt").write_text("1")
    import run
    return tmp_path / "fixtures", run.fixture_sha256(d)


def test_union_pairs_by_index_and_skips_sha_mismatch(fixtures):
    fdir, sha = fixtures
    recs = [review_rec("A", "a1", [fnd("a.py")], "2026-01-01T00:00:01Z", sha),
            review_rec("B", "b1", [fnd("b.py")], "2026-01-01T00:00:02Z", sha),
            review_rec("A", "a2", [fnd("a.py")], "2026-01-01T00:00:03Z", sha),
            review_rec("B", "b2", [], "2026-01-01T00:00:04Z", "other"),   # sha differs from a2: skipped
            review_rec("A", "a0", [], "2026-01-01T00:00:00Z", sha, measured=False),
            review_rec("B", "b0", [fnd("b.py")], "2026-01-01T00:00:00Z", sha, measured=False)]
    warnings = []
    scores, skipped = report.union_scores(recs, "A", "B", fdir, warn=warnings.append)
    assert len(scores) == 1 and skipped == 1
    assert scores[0]["recall"] == 1.0 and scores[0]["matched"] == 2  # a1 covers D1, b1 covers D2
    assert any("different fixture sha256" in w for w in warnings)
    assert any("a2" in w and "b2" in w for w in warnings)


def test_union_warns_on_stale_fixture_and_old_records(fixtures):
    fdir, sha = fixtures
    recs = [review_rec("A", "a1", [fnd("a.py")], "t1", "stale"), review_rec("B", "b1", [], "t2", "stale"),
            review_rec("A", "a2", [], "t3", sha, with_list=False), review_rec("B", "b2", [], "t4", sha)]
    warnings = []
    scores, skipped = report.union_scores(recs, "A", "B", fdir, warn=warnings.append)
    assert len(scores) == 1 and skipped == 1  # the stale pair still counts, only warned about
    assert sum("on disk" in w for w in warnings) == 2 and any("no findings_list" in w for w in warnings)


def test_union_cli(tmp_path, capsys, monkeypatch, fixtures):
    fdir, sha = fixtures
    monkeypatch.setattr(report, "HERE", fdir.parent)
    p = tmp_path / "r.jsonl"
    p.write_text("\n".join(json.dumps(r) for r in [
        review_rec("A", "a1", [fnd("a.py")], "t1", sha), review_rec("B", "b1", [fnd("b.py"), fnd("q.py")], "t2", sha)]))
    report.main([str(p), "--union", "A", "B"])
    out = capsys.readouterr().out
    assert "== A+B (offline union, n=1)" in out and "recall" in out and "precision_warn" in out
    assert "unmatched_suggest" in out and "severity_agree" in out


# ---- grouping, duplicate run ids, union pairing
def test_group_splits_by_tier():
    rs = [rec("abcdefgh", 1, 1, tier="smoke"), rec("abcdefgh", 1, 1, tier="baseline"),
          rec("abcdefgh", 1, 1, tier="baseline")]
    g = report.group(rs, "commit")
    assert sorted((k, len(v)) for k, v in g.items()) == [(("c", "abcdefg", "baseline"), 2),
                                                          (("c", "abcdefg", "smoke"), 1)]
    assert sorted(report.group(rs, "case")) == [("c", "baseline"), ("c", "smoke")]


def test_load_drops_duplicate_run_ids_preferring_rederived(tmp_path):
    orig, again = rec("a", 1, 1), {**rec("a", 1, 1), "rederived": True, "marker": "new"}
    orig["run_id"] = again["run_id"] = "r1"
    other = {**rec("a", 1, 1), "run_id": "r2"}
    p1, p2 = tmp_path / "x.jsonl", tmp_path / "x.rederived.jsonl"
    p1.write_text("\n".join(json.dumps(r) for r in (orig, other)))
    p2.write_text(json.dumps(again))
    loaded = report.load([p1, p2])
    assert [r["run_id"] for r in loaded] == ["r1", "r2"] and loaded[0].get("marker") == "new"
    assert [r["run_id"] for r in report.load([p2, p1])] == ["r1", "r2"]


def test_union_only_pairs_the_same_tier(fixtures):
    fdir, sha = fixtures
    recs = [review_rec("A", "a1", [fnd("a.py")], "t1", sha, tier="smoke"),
            review_rec("B", "b1", [fnd("b.py")], "t2", sha, tier="smoke"),
            review_rec("A", "a2", [fnd("a.py")], "t3", sha, tier="baseline"),
            review_rec("B", "b2", [], "t4", sha, tier="baseline")]
    scores, _ = report.union_scores(recs, "A", "B", fdir, warn=lambda m: None)
    assert sorted(s["matched"] for s in scores) == [1, 2]  # smoke a1+b1, baseline a2+b2
    recs[1]["tier"] = "baseline"  # smoke has one A and no B now: counts differ
    with pytest.raises(report.UnionError, match="counts differ"):
        report.union_scores(recs, "A", "B", fdir, warn=lambda m: None)


def test_union_pairs_on_the_stored_run_index(fixtures):
    fdir, sha = fixtures
    # A's run 1 is unmeasured; B's run 1 is measured: counts differ, so refuse rather than shift pairs
    recs = [review_rec("A", "a0", [fnd("a.py")], "t1", sha, index=0),
            review_rec("A", "a1", [], "t2", sha, index=1, measured=False),
            review_rec("A", "a2", [], "t3", sha, index=2),
            review_rec("B", "b0", [fnd("b.py")], "t1", sha, index=0),
            review_rec("B", "b1", [], "t2", sha, index=1),
            review_rec("B", "b2", [fnd("b.py")], "t3", sha, index=2)]
    with pytest.raises(report.UnionError, match="measured counts differ"):
        report.union_scores(recs, "A", "B", fdir, warn=lambda m: None)
    recs[4]["measured"] = False  # both lost run 1: pairs are 0+0 and 2+2
    scores, _ = report.union_scores(recs, "A", "B", fdir, warn=lambda m: None)
    assert [s["matched"] for s in scores] == [2, 1]
    # same counts but different run indexes: refuse
    recs[4]["measured"], recs[1]["measured"] = True, True
    recs[2]["measured"] = recs[5]["measured"] = False
    recs[3]["run_index"] = 5
    with pytest.raises(report.UnionError, match="run indexes"):
        report.union_scores(recs, "A", "B", fdir, warn=lambda m: None)


def test_union_cli_refuses_with_a_message(tmp_path, capsys, monkeypatch, fixtures):
    fdir, sha = fixtures
    monkeypatch.setattr(report, "HERE", fdir.parent)
    p = tmp_path / "r.jsonl"
    p.write_text(json.dumps(review_rec("A", "a1", [], "t1", sha)))
    assert report.main([str(p), "--union", "A", "B"]) == 2
    assert "measured counts differ" in capsys.readouterr().err


def test_group_prints_n_per_metric_where_it_differs(tmp_path, capsys):
    a, b = rec("aaaaaaa1", 1, 10), rec("aaaaaaa1", 2, 12)
    a["derived"]["full_gate_runs"] = {"value": 3}  # b has none: this metric has n=1 of 2
    p = tmp_path / "r.jsonl"
    p.write_text("\n".join(json.dumps(dict(r, run_id=str(i))) for i, r in enumerate((a, b))))
    report.main([str(p)])
    lines = {ln.split()[0]: ln for ln in capsys.readouterr().out.splitlines() if ln.startswith("  ")}
    assert "n=1" in lines["full_gate_runs"] and "n=" not in lines["cost_usd"]
