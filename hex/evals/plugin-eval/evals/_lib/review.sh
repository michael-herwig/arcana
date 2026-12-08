#!/usr/bin/env bash
# Scaffold helpers for the hex-review cases. Sourced after repo.sh by each case's scaffold.sh.

# A small Python library on `main` with one passing test, hex memory and a local origin.
# $1 (optional): the Preferences bullet lines to write into hex.md.
py_repo() {
  base_repo
  git rm -q src/hello.sh test.sh
  mkdir -p src
  cat > CLAUDE.md <<'MD'
# stats

A tiny Python statistics library.

## Verification
Run `python3 -m unittest discover tests` before considering any change complete.
MD
  cat > src/stats.py <<'PY'
"""Small statistics helpers."""


def mean(values):
    return sum(values) / len(values)
PY
  mkdir -p tests
  cat > tests/test_stats.py <<'PY'
import sys
import unittest

sys.path.insert(0, "src")
import stats


class MeanTest(unittest.TestCase):
    def test_mean(self):
        self.assertEqual(stats.mean([1, 2, 3]), 2)


if __name__ == "__main__":
    unittest.main()
PY
  git add -A
  git commit -q -m "feat: stats library with mean"
  mkdir -p .agents/memory
  printf '# hex memory\n\n## Pointers\n\n- Verification: `CLAUDE.md` § Verification\n\n## Preferences\n\n%s\n## Memory\n' "${1:-}" > .agents/memory/hex.md
  git add .agents/memory/hex.md
  git commit -q -m "chore: hex memory"
  git push -q origin main
}

# A skill under .claude/skills (git-excluded; the runner adds the hex skills beside it).
# $1 name, $2 description, $3 body.
fixture_skill() {
  echo ".claude/" >> .git/info/exclude
  mkdir -p ".claude/skills/$1"
  printf -- '---\nname: %s\ndescription: %s\n---\n\n%s\n' "$1" "$2" "$3" > ".claude/skills/$1/SKILL.md"
}
