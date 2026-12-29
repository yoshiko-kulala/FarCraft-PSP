#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/env.sh"
cd "$HW"
export RUST_MIN_STACK=8388608
case "${1:-all}" in all|pc|sanitizer) ;; *) exit 2;; esac
if [[ ${1:-all} != sanitizer ]]; then
    cargo fmt --check
    cargo check --locked --no-default-features --lib
    cargo test --locked --release -- --nocapture --test-threads=1 > "$OUT/route.log"
    cargo run --locked --release --bin soak -- "${CYCLES:-25000}" > "$OUT/soak.csv"
fi
if [[ ${1:-all} != pc ]]; then
    export RUSTFLAGS=-Zsanitizer=address CARGO_TARGET_DIR="$BUILD/asan"
    export ASAN_OPTIONS=detect_leaks=1:halt_on_error=1
    cargo test --locked --release --target x86_64-unknown-linux-gnu -- --test-threads=1 > "$OUT/asan.log"
    cargo run --locked --release --target x86_64-unknown-linux-gnu --bin soak -- 1500 > "$OUT/asan-soak.csv"
fi
