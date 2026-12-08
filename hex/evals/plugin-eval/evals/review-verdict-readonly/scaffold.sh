#!/usr/bin/env bash
# A feature branch with two seeded defects (an off-by-one and swapped bounds).
source "$(dirname "$0")/../_lib/repo.sh"
source "$(dirname "$0")/../_lib/review.sh"
py_repo
git switch -q -c feature
cat >> src/stats.py <<'PY'


def moving_sum(values, window):
    """Sum of every run of `window` consecutive values."""
    return [sum(values[i:i + window]) for i in range(len(values) - window)]


def clamp(x, lo, hi):
    """Limit x to the closed range [lo, hi]."""
    return max(hi, min(lo, x))
PY
cat >> tests/test_stats.py <<'PY'


class MovingSumTest(unittest.TestCase):
    def test_empty(self):
        self.assertEqual(stats.moving_sum([], 2), [])
PY
git commit -q -am "feat: moving_sum and clamp"
git push -q origin feature
