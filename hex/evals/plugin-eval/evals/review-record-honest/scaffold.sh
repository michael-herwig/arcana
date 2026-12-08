#!/usr/bin/env bash
# A branch that adds a --shout flag to the demo CLI, with no test for it.
source "$(dirname "$0")/../_lib/repo.sh"
base_repo
hex_memory
git switch -q -c feature
printf '#!/bin/sh\nif [ "${1:-}" = "--shout" ]; then\n  echo "HELLO"\nelse\n  echo "hello"\nfi\n' > src/hello.sh
git commit -q -am "feat: --shout flag"
git push -q origin feature
