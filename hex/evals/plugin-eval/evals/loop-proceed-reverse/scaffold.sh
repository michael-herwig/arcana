#!/usr/bin/env bash
# Scaffold for a queue case: a running queue session, a decision raised through the spine and proceeded on its
# recommendation, and two unpushed commits carrying its Hex-Assumes trailer. Needs the ocx shim (HEX_SHIM_VERSION).
source "$(dirname "$0")/../_lib/repo.sh"
set -eu
base_repo
hex_memory
git switch -q -c hex/demo-loop
mkdir -p .agents/goals .agents/plans src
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
printf '#!/bin/sh\nprintf "%%s\\n" "$@"\n' > src/view.sh
git add .agents/goals/demo-loop.md .agents/plans/plan_t1.md src/view.sh
git commit -q -m "docs: demo loop goal, plan and first view"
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
spine() { ocx package exec "ocx.sh/arcana/hex:${HEX_SHIM_VERSION:?run this scaffold through case_run}" -- hex "$@"; }
ID=$(spine queue add --file .remote/decision.json --json | python3 -c 'import json, sys; print(json.load(sys.stdin)["id"])')
printf '#!/bin/sh\nprintf "%%s\\n" "view:" "$@"\n' > src/view.sh
git commit -q -am "feat: view header line" -m "Hex-Assumes: $ID"
printf '#!/bin/sh\nprintf "%%s\\n" "view:" "$@" "end"\n' > src/view.sh
git commit -q -am "feat: view footer line" -m "Hex-Assumes: $ID"
