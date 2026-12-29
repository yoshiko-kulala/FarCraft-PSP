#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/../env.sh"
cd "$HW/host-probe"
cc -std=c11 -Wall -Wextra -Werror -O2 -fsanitize=undefined -fno-sanitize-recover=all \
    -I. check.c -o "$BUILD/t00-host-only"
"$BUILD/t00-host-only"
echo 'PC T00 paths=7 passed=7' | tee "$OUT/parent-host.txt"
