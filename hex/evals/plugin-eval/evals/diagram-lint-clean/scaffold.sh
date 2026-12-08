#!/usr/bin/env bash
# A small store script whose data model is the open decision.
source "$(dirname "$0")/../_lib/repo.sh"
base_repo
printf '#!/bin/sh\n# store: appends one record per call\necho "$1" >> records.txt\n' > src/store.sh
git add -A
git commit -q -m "feat: store script"
git push -q origin main
hex_memory
