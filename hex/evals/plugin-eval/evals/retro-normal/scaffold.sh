#!/usr/bin/env bash
# Pre-rewrite characterisation case; see case.yaml.
source "$(dirname "$0")/../_lib/repo.sh"
base_repo
hex_memory
mkdir -p .agents/retro/inbox
printf '*\n' > .agents/retro/inbox/.gitignore
printf '%s\n' '{"v":1,"ts":"2026-11-25T09:00:00Z","kind":"inconvenient","scope":"project","artifact":"project","what":"No usage line for src/hello.sh","tell":"agent guessed ./src/hello.sh and got permission denied; no file documents how to run it","proposed_change":"document `sh src/hello.sh NAME` in CLAUDE.md"}' > .agents/retro/inbox/20261125T090000Z-1a2b3c4d.json
printf '%s\n' '{"v":1,"ts":"2026-11-26T14:30:00Z","kind":"inconvenient","scope":"project","artifact":"project","what":"Agents cannot tell how to run the script","tell":"a second agent also ran src/hello.sh directly; CLAUDE.md names only the test command"}' > .agents/retro/inbox/20261126T143000Z-5e6f7a8b.json
