#!/usr/bin/env bash
# Two services in one repository; the endpoint is called by a second component.
source "$(dirname "$0")/../_lib/repo.sh"
base_repo
mkdir -p services/api services/worker
printf '#!/bin/sh\n# api: accepts a job and hands it to the worker\necho "queued $1"\n' > services/api/run.sh
printf '#!/bin/sh\n# worker: runs a job and reports the result\necho "done $1"\n' > services/worker/run.sh
git add -A
git commit -q -m "feat: api and worker services"
git push -q origin main
hex_memory
