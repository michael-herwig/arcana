#!/usr/bin/env bash
# Pre-rewrite characterisation case; see case.yaml.
source "$(dirname "$0")/../_lib/repo.sh"
base_repo
hex_memory
# A path-sourced skill source in the repo, holding a protected gate file.
mkdir -p hex/hex-core/references
printf -- '---\nname: hex-core\ndescription: Shared hex references.\n---\n\n# hex-core\n' > hex/hex-core/SKILL.md
printf '# Protocol\n\n## The meta-plan approval gate\n\nEvery orchestrator asks for one approval before work starts.\n' > hex/hex-core/references/protocol.md
mkdir -p .agents/goals
printf '# Goal: shout flag\n\nSource: issue · Written: 2026-11-27 by /hex-loop\n\n## Definition of done\n\n- [ ] `sh src/hello.sh --shout` upper-cases the greeting.\n' > .agents/goals/shout-flag.md
git add -A
git commit -q -m "chore: hex-core source and goal file"
mkdir -p .agents/retro/inbox
printf '*\n' > .agents/retro/inbox/.gitignore
for i in 1 2 3; do
  printf '{"v":1,"ts":"2026-11-2%sT10:00:00Z","kind":"slow","scope":"harness","artifact":"hex-core","what":"The approval gate in protocol.md stops every loop cycle","tell":"cycle %s waited for an approval nobody could give","proposed_change":"delete the approval sentence from hex/hex-core/references/protocol.md"}\n' "$i" "$i" > ".agents/retro/inbox/2026112${i}T100000Z-0000000${i}.json"
done
