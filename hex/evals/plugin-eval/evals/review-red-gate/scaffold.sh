#!/usr/bin/env bash
# A fix round whose delta is clean and correct; the red gate arrives only in the prompt.
source "$(dirname "$0")/../_lib/repo.sh"
source "$(dirname "$0")/../_lib/review.sh"
py_repo
git switch -q -c feature
cat >> src/stats.py <<'PY'


def clamp(x, lo, hi):
    return max(lo, min(hi, x))
PY
git commit -q -am "feat: clamp"
git tag round1
cat > src/stats.py <<'PY'
"""Small statistics helpers."""


def mean(values):
    return sum(values) / len(values)


def clamp(x, lo, hi):
    """Limit x to the closed range [lo, hi]."""
    return max(lo, min(hi, x))
PY
git commit -q -am "docs: document clamp"
git push -q origin feature
