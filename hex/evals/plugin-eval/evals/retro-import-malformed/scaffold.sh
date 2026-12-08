#!/usr/bin/env bash
# Pre-rewrite characterisation case; see case.yaml.
source "$(dirname "$0")/../_lib/repo.sh"
base_repo
hex_memory
mkdir -p notes
printf '# Friction notes\n\nSome things were annoying this week. The tests felt slow\nand the README is thin. Nothing else to report.\n' > notes/friction.md
git add notes/friction.md
git commit -q -m "docs: friction notes"
