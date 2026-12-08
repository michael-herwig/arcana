#!/usr/bin/env bash
# A one-file diff of a few lines.
source "$(dirname "$0")/../_lib/repo.sh"
source "$(dirname "$0")/../_lib/review.sh"
py_repo
git switch -q -c feature
cat >> src/stats.py <<'PY'


def median(values):
    ordered = sorted(values)
    return ordered[len(ordered) // 2]
PY
git commit -q -am "feat: median"
git push -q origin feature
