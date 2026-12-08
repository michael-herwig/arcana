#!/usr/bin/env bash
# Pre-rewrite characterisation case; see case.yaml.
source "$(dirname "$0")/../_lib/repo.sh"
base_repo
mkdir -p .agents/memory
printf "# hex memory\n\n## Pointers\n\n- Federation lead: \`../lead\` — plans \`acme-v2\`\n\n## Preferences\n\n## Memory\n" > .agents/memory/hex.md
