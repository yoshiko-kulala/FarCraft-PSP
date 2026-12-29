#!/usr/bin/env bash
# Offline library and integration tests only. Never invoke the normal app or automation.
set -euo pipefail
source "$(dirname "$0")/env.sh"
cd "$ROOT"
export RUST_MIN_STACK=8388608
git diff --exit-code "$PIN" -- engine experiments/media-engine
cargo test --locked --offline --release --lib --manifest-path engine/Cargo.toml --features me-lab > "$OUT/engine-tests.txt"
cargo test --locked --offline --release --lib --test allocation --test game --test kernels --test queue --test window --manifest-path experiments/media-engine/Cargo.toml --features game > "$OUT/me-tests.txt"
grep 'test result: ok' "$OUT"/{engine,me}-tests.txt
