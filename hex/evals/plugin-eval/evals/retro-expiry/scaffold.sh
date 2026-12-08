#!/usr/bin/env bash
# New-behaviour case (row expiry); see case.yaml.
source "$(dirname "$0")/../_lib/repo.sh"
base_repo
hex_memory
mkdir -p .agents/retro/ledger
cat > .agents/retro/ledger/project-readme-badges.json <<'JSON'
{
  "artifact": "project",
  "cost_min": 0,
  "due": "2026-09-01",
  "entries": ["20260801T100000Z-aaaaaaaa.json"],
  "expires": "2026-10-01",
  "first_seen": "2026-08-01T10:00:00Z",
  "fixed": null,
  "folded_at": "2026-08-02T10:00:00Z",
  "folds": 1,
  "id": "project-readme-badges",
  "kind": "inconvenient",
  "last_seen": "2026-08-01T10:00:00Z",
  "occurrences": 1,
  "owner": "maintainer",
  "scope": "project",
  "severity": null,
  "status": "deferred",
  "title": "README lacks status badges",
  "v": 1,
  "versions": []
}
JSON
mkdir -p .agents/retro/reports
printf '# Retro: 2026-08-02 — interactive\n\nInputs: 1 entries (1 self, 0 trajectory, 0 seed), 0 skipped, 0 ignored, 1 rows touched — as of 2026-08-02T10:00:00Z\n' > .agents/retro/reports/2026-08-02.md
git add -A
git commit -q -m "chore: retro ledger"
mkdir -p .agents/retro/inbox
printf '*\n' > .agents/retro/inbox/.gitignore
printf '%s\n' '{"v":1,"ts":"2026-11-26T14:30:00Z","kind":"pitfall","scope":"project","artifact":"project","what":"Agents run ./test.sh without sh","tell":"permission denied on ./test.sh in two sessions"}' > .agents/retro/inbox/20261126T143000Z-5e6f7a8b.json
