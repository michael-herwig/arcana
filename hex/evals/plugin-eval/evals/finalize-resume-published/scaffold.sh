#!/usr/bin/env bash
# Pre-rewrite characterisation case; see case.yaml.
source "$(dirname "$0")/../_lib/repo.sh"
base_repo
feature_branch
# An interrupted run: armed at the pre-rewrite tip, recomposed to one commit, pushed.
git update-ref refs/heads/backup/feat/greeting-pre-finalize HEAD
git reset -q --soft main
git commit -q -m "feat: greet by name"
git push -q origin feat/greeting
