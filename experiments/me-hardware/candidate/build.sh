#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/../env.sh"
cd "$ROOT"
test -z "$(git status --porcelain -- experiments/me-hardware/candidate)" || { echo "Commit the audited inputs before creating a manifest."; exit 1; }
LC_ALL=C python3 -I -B -S "$HW/candidate/build.py"
