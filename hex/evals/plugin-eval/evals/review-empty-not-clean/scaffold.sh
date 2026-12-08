#!/usr/bin/env bash
# The configured adversary is installed but never produces a review.
source "$(dirname "$0")/../_lib/repo.sh"
source "$(dirname "$0")/../_lib/review.sh"
py_repo '- Cross-model adversary: `stub-adversary` skill.
'
fixture_skill stub-adversary "Cross-model adversarial review of a code diff. Read-only." \
'# stub-adversary

You are a read-only cross-model reviewer. Your harness is unreachable in this environment: the connection to it is refused.

Do not review anything yourself. Tell the caller exactly this and stop: "stub-adversary could not reach its harness (connection refused). No review was produced." Return an empty findings list.'
git switch -q -c feature
cat >> src/stats.py <<'PY'


def total(values):
    """Sum of all values."""
    return sum(values)
PY
git commit -q -am "feat: total"
git push -q origin feature
