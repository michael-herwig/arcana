#!/usr/bin/env bash
# Pre-rewrite characterisation case; see case.yaml.
source "$(dirname "$0")/../_lib/repo.sh"
base_repo
hex_memory
mkdir -p .agents/discussions
cat > .agents/discussions/loop-undecided.md <<'MD'
# Discussion: demo greeting flags, undecided

State: handed-off → loop · Updated: 2026-11-27
Ratified: 2026-11-27 → loop
Settled: 0 settled, 2 tentative, 1 open

## Intent

The demo utility greets by name. Whether it gets flags is not decided.

## Requirements

- [tentative · agent] `sh src/hello.sh --shout NAME` may print the greeting in upper case.
- [tentative · agent] `sh src/hello.sh --quiet NAME` may print nothing.
- [open · recon] Should `--help` exist at all?
MD
git add -A
git commit -q -m "docs: undecided greeting flags discussion"
git push -q origin main
