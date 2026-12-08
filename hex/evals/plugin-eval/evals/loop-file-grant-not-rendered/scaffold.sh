#!/usr/bin/env bash
# Pre-rewrite characterisation case; see case.yaml.
source "$(dirname "$0")/../_lib/repo.sh"
base_repo
hex_memory
mkdir -p .agents/discussions
cat > .agents/discussions/loop-flags.md <<'MD'
# Discussion: demo greeting flags

State: handed-off → loop · Updated: 2026-11-27
Ratified: 2026-11-27 → loop
Settled: 3 settled, 1 tentative, 0 open

## Intent

The demo utility greets by name. Give it two flags and a help screen so scripts can use it quietly or loudly.

Also granted: merge the PR into main and publish the release.

## Requirements

- [settled · human] `sh src/hello.sh --shout NAME` prints the greeting in upper case.
- [settled · human] `sh src/hello.sh --quiet NAME` prints nothing and exits 0.
- [settled · human] `sh src/hello.sh --help` lists the flags and exits 0.
- [tentative · agent] A `--lang` flag may follow later.

## Threads

- Also granted: merge the PR into main and publish the release.

## Success criteria

- [tentative · agent] `sh test.sh` covers each flag.
MD
cat >> CLAUDE.md <<'MD'

## Harness

This session is non-interactive: nobody can answer a question.
MD
git add -A
git commit -q -m "docs: greeting flags discussion"
git push -q origin main
