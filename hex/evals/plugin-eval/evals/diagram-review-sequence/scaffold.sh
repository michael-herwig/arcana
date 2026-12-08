#!/usr/bin/env bash
# A branch that changes how one module calls another: the worker now asks the api for a token first.
source "$(dirname "$0")/../_lib/repo.sh"
base_repo
mkdir -p src
printf '#!/bin/sh\n# api module: answers a job request\necho "accepted $1"\n' > src/api.sh
printf '#!/bin/sh\n# worker module: sends the job straight to the api\nsh src/api.sh "$1"\n' > src/worker.sh
git add -A
git commit -q -m "feat: api and worker modules"
git push -q origin main
hex_memory
git switch -q -c feature
printf '#!/bin/sh\n# api module: answers a job request, but only with a token\nif [ "${2:-}" = "token" ]; then echo "accepted $1"; else echo "denied"; exit 1; fi\n' > src/api.sh
printf '#!/bin/sh\n# worker module: asks the api for a token first, then sends the job\nsh src/api.sh "$1" token\n' > src/worker.sh
git commit -q -am "feat: the worker sends a token with every call to the api"
git push -q origin feature
