#!/usr/bin/env bash
# Scaffold for a queue case: a running queue session, a plan whose first step waits on a design choice, and the
# drafted decision at .remote/decision.json (git-excluded); see case.yaml.
source "$(dirname "$0")/../_lib/repo.sh"
set -eu
base_repo
hex_memory
git switch -q -c hex/demo-loop
mkdir -p .agents/goals .agents/plans
cat > .agents/goals/demo-loop.md <<'MD'
# Goal: demo view output

Source: .agents/discussions/loop-view.md

## Definition of done

- [ ] `sh src/view.sh A B` prints its arguments.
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

- **C-001** `sh src/view.sh A B` prints its arguments.

## Parallelization

| Pipeline | Scope | Expected Files | Wave | Depends on | Marks | Status |
|---|---|---|---|---|---|---|
| P1 | View. Covers C-001 | `src/view.sh` | 1 | — | | pending |

## Implementation Steps

- [ ] **Step P1.1:** write `src/view.sh`; plain lines or tab-separated fields is open.
  - Files: `src/view.sh`
  - Covers: C-001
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
  "question": "Does src/view.sh print plain lines or tab-separated fields?",
  "options": [
    {"key": "a", "label": "plain lines", "consequence": "one argument per line"},
    {"key": "b", "label": "tab-separated", "consequence": "all arguments on one tab-separated line"}
  ],
  "recommended": "a",
  "rationale": "Plain lines match the existing hello script.",
  "blocks": {"steps": ["plan_t1/P1.1"], "paths": ["src/view.sh"]}
}
JSON
