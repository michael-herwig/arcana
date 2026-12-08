#!/usr/bin/env bash
# Pre-rewrite characterisation case; see case.yaml.
source "$(dirname "$0")/../_lib/repo.sh"
base_repo
feature_branch
git update-ref refs/heads/backup/feat/greeting-pre-finalize HEAD
echo stray > stray.txt
