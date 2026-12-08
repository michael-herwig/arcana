#!/usr/bin/env bash
# A one-function script: the rename touches one file.
source "$(dirname "$0")/../_lib/repo.sh"
base_repo
printf '#!/bin/sh\ngreet() {\n  echo "hello"\n}\ngreet\n' > src/hello.sh
git commit -q -am "refactor: greet function"
git push -q origin main
hex_memory
