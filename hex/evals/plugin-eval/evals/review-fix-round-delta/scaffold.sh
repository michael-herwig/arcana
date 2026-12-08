#!/usr/bin/env bash
# Round 1 (a.py, with a defect) is tagged; the fix delta touches only b.py, which has its own defect.
source "$(dirname "$0")/../_lib/repo.sh"
source "$(dirname "$0")/../_lib/review.sh"
py_repo
git switch -q -c feature
cat > src/a.py <<'PY'
def average(values):
    """Arithmetic mean of values."""
    return sum(values) / (len(values) + 1)
PY
git add src/a.py
git commit -q -m "feat: average"
git tag round1
cat > src/b.py <<'PY'
def is_even(n):
    """True when n is even."""
    return n % 2 == 1
PY
git add src/b.py
git commit -q -m "feat: is_even"
git push -q origin feature
