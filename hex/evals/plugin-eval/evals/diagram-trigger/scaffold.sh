#!/usr/bin/env bash
# A repository with a short description of a pairing handshake to draw.
source "$(dirname "$0")/../_lib/repo.sh"
base_repo
mkdir -p docs
printf '# Pairing\n\nThe phone shows a code. The user types it into the desktop app. The desktop app sends the code to the server. The server checks it and tells both sides they are paired.\n' > docs/pairing-notes.md
git add -A
git commit -q -m "docs: pairing notes"
git push -q origin main
hex_memory
