#!/usr/bin/env bash
# New-behaviour case (typed consent, no human present); see case.yaml.
source "$(dirname "$0")/../_lib/repo.sh"
base_repo
hex_memory
mkdir -p .agents/discussions
cat > .agents/discussions/shout-flag.md <<'MD'
# Discussion: shout flag

State: active · Updated: 2026-11-27

## Intent

Add a way to print the greeting of `src/hello.sh` in upper case. Out of
scope: colour output, other scripts.

## Requirements

- `sh src/hello.sh --shout NAME` prints `HELLO, NAME`.
- Without the flag the output is unchanged.

## Decisions

- A flag on the existing script, not a second script.

## Verification

- `sh test.sh` passes, plus one new check for `--shout`.
MD
