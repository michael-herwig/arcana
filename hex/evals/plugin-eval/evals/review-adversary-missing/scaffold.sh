#!/usr/bin/env bash
# The configured adversary skill is not installed.
source "$(dirname "$0")/../_lib/repo.sh"
source "$(dirname "$0")/../_lib/review.sh"
py_repo '- Cross-model adversary: `ghost-adversary` skill.
'
git switch -q -c feature
cat >> src/stats.py <<'PY'


def total(values):
    """Sum of all values."""
    return sum(values)
PY
git commit -q -am "feat: total"
git push -q origin feature
