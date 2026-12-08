#!/usr/bin/env python3
"""Compare eval records: per (case, commit) ranges, and a two-commit comparison.

Usage: report.py <records.jsonl ...> [--by commit|case] [--compare A B] [--union CASE_A CASE_B]
"""
import argparse
import json
import statistics
import sys
from collections import defaultdict
from pathlib import Path

import run

HERE = Path(__file__).resolve().parent
DIFFICULTIES = ("easy", "medium", "hard")

NOTE = ("Note: a baseline comparison is indicative only, and only where the ranges do not overlap. "
        "Non-measured records are excluded.")


def dedupe_runs(recs):
    """One record per run_id, in first-seen order; a rederived copy wins over its original."""
    by_id, out = {}, []
    for r in recs:
        rid = r.get("run_id") if isinstance(r, dict) else None
        if rid is None:
            out.append(r)
        elif rid not in by_id:
            by_id[rid] = len(out)
            out.append(r)
        elif r.get("rederived") and not out[by_id[rid]].get("rederived"):
            out[by_id[rid]] = r
    return out


def load(paths):
    recs = []
    for p in paths:
        with open(p) as f:
            recs += [json.loads(line) for line in f if line.strip()]
    return dedupe_runs(recs)


def _get(r, *path):
    for k in path:
        r = r.get(k) if isinstance(r, dict) else None
    return r


def metrics(r):
    """Flat metric dict for one record; absent values are None."""
    s = r.get("score") or {}
    adv = _get(r, "derived", "adversary") or {}
    sp = _get(r, "derived", "sleep_poll_calls") or {}
    tokens = r.get("tokens")
    by_diff = s.get("recall_by_difficulty") or {}
    return {
        "cost_usd": r.get("cost_usd"),
        "wall_s": r.get("wall_s"),
        "tokens": sum(tokens.values()) if tokens else None,
        "num_turns": r.get("num_turns"),
        "score": s.get("score") if s.get("type") == "hidden-tests" else None,
        "recall": s.get("recall"),
        "precision": s.get("precision"),
        "precision_warn": s.get("precision_warn"),
        "unmatched_suggest": s.get("unmatched_suggest"),
        "decoy_hits": len(s["decoy_hits"]) if "decoy_hits" in s else None,
        "severity_agree": _get(s, "severity", "agree_share"),
        **{f"recall_{d}": (by_diff[d][0] / by_diff[d][1]) if by_diff.get(d) and by_diff[d][1] else None
           for d in DIFFICULTIES},
        "gate_time_share": _get(r, "derived", "gate_time_share", "value"),
        "sleep+poll": (sp["sleep"] + sp["poll"]) if "sleep" in sp else None,
        "adv_available": adv.get("available"),
        "adv_attempts": adv.get("attempts"),
        **{k: _get(r, "derived", k, "value") for k in ("full_gate_runs", "review_calls", "fix_rounds", "subagents",
                                                  "workflow_agents", "agents_total")},
    }


METRIC_NAMES = list(metrics({}))


def rng(values):
    v = [x for x in values if x is not None]
    return (min(v), statistics.median(v), max(v)) if v else None


def fmt(t):
    return "-" if t is None else " / ".join(f"{x:.4g}" for x in t)


def overlap(a, b):
    return a is not None and b is not None and a[0] <= b[2] and b[0] <= a[2]


def split_measured(recs):
    return [r for r in recs if r.get("measured")], [r for r in recs if not r.get("measured")]


def group(recs, by):
    g = defaultdict(list)
    for r in recs:
        tier = r.get("tier") or "-"
        g[(r["case"], r["commit"][:7], tier) if by == "commit" else (r["case"], tier)].append(r)
    return g


def print_groups(recs, by):
    for key, rs in sorted(group(recs, by).items()):
        ok, bad = split_measured(rs)
        print(f"== {' '.join(key)}: n={len(ok)}" + (f" ({len(bad)} non-measured excluded)" if bad else "")
              + (" (cost: not counted)" if any(r.get("cost_note") for r in rs) else ""))
        ms = [metrics(r) for r in ok]
        for name in METRIC_NAMES:
            vals = [m[name] for m in ms if m[name] is not None]
            t = rng(vals)
            if t:
                print(f"  {name:16} min/median/max  {fmt(t)}" + (f"  (n={len(vals)})" if len(vals) != len(ok) else ""))


def paired_diffs(recs, a, b, metric):
    """B minus A per adjacent (A then B) pair within one decision-grade batch."""
    by_batch = defaultdict(list)
    for r in recs:
        if r.get("tier") == "decision-grade" and r.get("measured"):
            by_batch[r["batch_id"]].append(r)
    diffs = []
    for rs in by_batch.values():
        rs.sort(key=lambda r: r["started_at"])
        i = 0
        while i < len(rs) - 1:
            x, y = rs[i], rs[i + 1]
            if x["commit"].startswith(a) and y["commit"].startswith(b):
                diffs.append(y[metric] - x[metric])
                i += 2
            else:
                i += 1
    return diffs


def print_compare(recs, a, b):
    for case in sorted({r["case"] for r in recs}):
        rs = [r for r in recs if r["case"] == case]
        ra = [metrics(r) for r in rs if r["measured"] and r["commit"].startswith(a)]
        rb = [metrics(r) for r in rs if r["measured"] and r["commit"].startswith(b)]
        if not ra or not rb:
            continue
        print(f"== {case}: {a} (n={len(ra)}) vs {b} (n={len(rb)})")
        for name in METRIC_NAMES:
            ta, tb = rng([m[name] for m in ra]), rng([m[name] for m in rb])
            if ta or tb:
                print(f"  {name:16} {a}: {fmt(ta)}  |  {b}: {fmt(tb)}  |  "
                      f"ranges {'overlap' if overlap(ta, tb) else 'do not overlap'}")
        for metric in ("cost_usd", "wall_s"):
            d = paired_diffs(rs, a, b, metric)
            if d:
                sd = f"{statistics.stdev(d):.4g}" if len(d) > 1 else "n/a"
                print(f"  paired {metric} ({b} - {a}): n={len(d)} mean={statistics.mean(d):.4g} sd={sd}")


UNION_METRICS = ("recall", "precision_warn", "decoy_hits", "unmatched_suggest", "severity_agree")


class UnionError(ValueError):
    """The two arms cannot be paired; the union is refused."""


def _pairs(case_a, case_b, tier, cols):
    """Pair the measured records of one tier: on the stored run_index when every record has a
    unique one, else by position. Refuses when the counts or the run indexes differ."""
    a, b = cols
    if len(a) != len(b):
        raise UnionError(f"refusing the union {case_a}+{case_b} (tier {tier}): measured counts differ "
                         f"({len(a)} vs {len(b)}); a run lost on one side would shift every later pair")
    idx = [[r.get("run_index") for r in col] for col in cols]
    if all(isinstance(i, int) for col in idx for i in col) and all(len(set(col)) == len(col) for col in idx):
        if set(idx[0]) != set(idx[1]):
            raise UnionError(f"refusing the union {case_a}+{case_b} (tier {tier}): measured run indexes "
                             f"differ ({sorted(idx[0])} vs {sorted(idx[1])})")
        by_b = {r["run_index"]: r for r in b}
        return [(r, by_b[r["run_index"]]) for r in sorted(a, key=lambda r: r["run_index"])]
    return list(zip(a, b))


def union_scores(recs, case_a, case_b, fixtures_dir=None, warn=None):
    """Re-score the concatenated findings of each case's paired measured records against the key.

    Pairs are formed per tier, never across tiers (see _pairs). Returns (scores, skipped). A pair
    is skipped when its records saw different fixture shas, or when a record has no findings_list
    (recorded before it existed). Raises UnionError when the arms cannot be paired.
    """
    fixtures_dir = Path(fixtures_dir) if fixtures_dir else HERE / "fixtures"
    warn = warn or (lambda m: print(m, file=sys.stderr))
    recs = dedupe_runs(recs)
    measured = [[r for r in recs if r["case"] == c and r.get("measured")] for c in (case_a, case_b)]
    tiers = sorted({r.get("tier") for col in measured for r in col}, key=str)
    current, scores, skipped = {}, [], 0
    for tier in tiers:
        cols = [sorted((r for r in col if r.get("tier") == tier), key=lambda r: r["started_at"])
                for col in measured]
        for x, y in _pairs(case_a, case_b, tier, cols):
            name = _get(x, "fixture", "name")
            if (_get(x, "fixture", "sha256") != _get(y, "fixture", "sha256")
                    or name != _get(y, "fixture", "name")):
                warn(f"warning: skipping pair {x['run_id']} + {y['run_id']}: different fixture sha256")
                skipped += 1
                continue
            if name not in current:
                current[name] = run.fixture_sha256(fixtures_dir / name)
            for r in (x, y):
                if _get(r, "fixture", "sha256") != current[name]:
                    warn(f"warning: record {r['run_id']} ran against a different {name} fixture "
                         f"than the one on disk")
            la, lb = (_get(r, "score", "findings_list") for r in (x, y))
            if "findings_list" not in (x.get("score") or {}) or "findings_list" not in (y.get("score") or {}):
                warn(f"warning: skipping pair {x['run_id']} + {y['run_id']}: no findings_list")
                skipped += 1
                continue
            key = json.loads((fixtures_dir / name / "answer_key.json").read_text())
            scores.append(run.score_review(None if la is None and lb is None else (la or []) + (lb or []), key))
    return scores, skipped


def print_union(recs, case_a, case_b):
    scores, _ = union_scores(recs, case_a, case_b)
    print(f"== {case_a}+{case_b} (offline union, n={len(scores)})")
    ms = [metrics({"score": s}) for s in scores]
    for name in UNION_METRICS:
        t = rng([m[name] for m in ms])
        if t:
            print(f"  {name:16} min/median/max  {fmt(t)}")


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("records", nargs="+")
    ap.add_argument("--by", choices=["commit", "case"], default="commit")
    ap.add_argument("--compare", nargs=2, metavar=("A", "B"))
    ap.add_argument("--union", nargs=2, metavar=("CASE_A", "CASE_B"))
    a = ap.parse_args(argv)
    recs = load(a.records)
    if a.union:
        try:
            print_union(recs, *a.union)
        except UnionError as e:
            print(f"error: {e}", file=sys.stderr)
            return 2
    elif a.compare:
        print_compare(recs, *a.compare)
    else:
        print_groups(recs, a.by)
    print(NOTE)
    return 0


if __name__ == "__main__":
    sys.exit(main())
