#!/usr/bin/env bash
# Only the audited PC/PPSSPP entry points of the immutable ME-41 archive.
set -euo pipefail
source "$(dirname "$0")/env.sh"
tree="$BUILD/me41"
mkdir -p "$tree" "$OUT/replay"
if [[ ! -e "$tree/prepared" ]]; then
    git -C "$ROOT" archive "$PIN" -- app engine experiments/media-engine | tar -xf - -C "$tree"
    sed -i 's|== research/media-engine |== research/me-hardware |' "$tree/experiments/media-engine/env.sh"
    sed -i 's/$(git rev-parse --short HEAD)/4342b98/' "$tree/experiments/media-engine/game-build.sh"
    printf '%s\n' "$PIN" > "$tree/prepared"
fi
[[ $(cat "$tree/prepared") == "$PIN" ]]
cc -Wall -Werror -O2 "$HW/no-network.c" -o "$BUILD/PPSSPP_ONLY"
export HEADLESS="$BUILD/PPSSPP_ONLY"
cd "$tree/experiments/media-engine"
case "${1:-game}" in
game)
    ME_SERIES=reserve41 ./game-build.sh me > "$OUT/replay/me-build.log" 2>&1
    cp "$tree/build/reserve41/target/mipsel-sony-psp/release/farcraft-psp" "$tree/build/reserve41/PPSSPP_ONLY-me/worker.elf"
    ME_SERIES=reserve41 ./game-build.sh cpu > "$OUT/replay/cpu-build.log" 2>&1 ;;
stream)
    ./build.sh > "$OUT/replay/probe-build.log" 2>&1
    ./rust.sh > "$OUT/replay/rust-build.log" 2>&1
    ./rust.sh --features stream > "$OUT/replay/stream-build.log" 2>&1
    export OUTPUT="$OUT/replay" BUILD="$tree/build/me"
    python3 -u tests/ppsspp.py > "$OUT/replay/legacy.log" ;;
runs)
    mkdir -p "$tree/build/parallel"
    python3 -u "$HW/replay.py" > "$OUT/replay/game.log" ;;
*) exit 2;;
esac
