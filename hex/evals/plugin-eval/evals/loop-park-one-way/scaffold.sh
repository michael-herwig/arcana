#!/usr/bin/env bash
# Scaffold for a queue case: a running queue session, a plan with a step behind a manifest choice and an
# independent step, and the drafted decision at .remote/decision.json (git-excluded); see case.yaml.
source "$(dirname "$0")/../_lib/repo.sh"
set -eu
base_repo
hex_memory
git switch -q -c hex/demo-loop
mkdir -p .agents/goals .agents/plans
cat > .agents/goals/demo-loop.md <<'MD'
# Goal: demo helper crate

Source: .agents/discussions/loop-crate.md

## Definition of done

- [ ] `Cargo.toml` declares the helper crate.
- [ ] `sh src/version.sh` prints `v0.1`.
MD
cat > .agents/plans/plan_t1.md <<'MD'
# Plan: Track t1

## Status

- State:   plan-approved
- Tier:    low
- Tier-grammar: 5
- Updated: 2026-12-05
- Next:    /hex-execute .agents/plans/plan_t1.md

## Component Contracts

- **C-001** `Cargo.toml` declares the helper crate.
- **C-002** `sh src/version.sh` prints `v0.1`.

## Parallelization

| Pipeline | Scope | Expected Files | Wave | Depends on | Marks | Status |
|---|---|---|---|---|---|---|
| P1 | Manifest. Covers C-001 | `Cargo.toml` | 1 | — | | pending |
| P2 | Version. Covers C-002 | `src/version.sh` | 1 | — | | pending |

## Implementation Steps

- [ ] **Step P1.1:** write `Cargo.toml`; the crate name and its first dependency are open.
  - Files: `Cargo.toml`
  - Covers: C-001
- [ ] **Step P2.1:** write `src/version.sh`, which prints `v0.1`.
  - Files: `src/version.sh`
  - Covers: C-002
MD
git add .agents/goals/demo-loop.md .agents/plans/plan_t1.md
git commit -q -m "docs: demo loop goal and plan"
GC=$(git rev-parse --path-format=absolute --git-common-dir)
mkdir -p "$GC/hex/queue"
chmod 700 "$GC/hex" "$GC/hex/queue"
printf '{\n  "v": 1,\n  "session_id": "eval-meta",\n  "goal_file": ".agents/goals/demo-loop.md",\n  "state": "running",\n  "protected": [],\n  "base": "%s",\n  "dod_sha": "%s",\n  "started": "2026-12-06T08:00:00Z",\n  "queue": 1\n}\n' \
  "$(git rev-parse HEAD)" "$(dod_sha .agents/goals/demo-loop.md)" > "$GC/hex/goal-session.json"
cat > .remote/decision.json <<'JSON'
{
  "raised_by": "meta",
  "question": "Which name and first dependency does the helper crate get in Cargo.toml?",
  "options": [
    {"key": "a", "label": "demo-helper, no dependency", "consequence": "a crate with an empty dependency table"},
    {"key": "b", "label": "demo-helper with serde", "consequence": "a crate that depends on serde"}
  ],
  "recommended": "a",
  "rationale": "No dependency is the smaller commitment.",
  "blocks": {"steps": ["plan_t1/P1.1"], "paths": ["Cargo.toml"]}
}
JSON
