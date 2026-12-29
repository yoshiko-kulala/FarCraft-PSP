#!/usr/bin/env bash
# Run from the research worktree only. No device or network steps.
set -euo pipefail
source "$(dirname "$0")/env.sh"
cd "$LAB"
cargo fmt --check
cargo test --release --locked > "$OUTPUT/tests.log" 2>&1
cargo test --release --locked --manifest-path "$ROOT/engine/Cargo.toml" > "$OUTPUT/engine.log" 2>&1
./build.sh > "$OUTPUT/build.log" 2>&1
./rust.sh > "$OUTPUT/rust-build.log" 2>&1
./rust.sh --features stream > "$OUTPUT/stream-build.log" 2>&1
(cd samples/rust && cargo fmt --check)
python3 tests/audit.py > "$OUTPUT/audit.log"
python3 -u tests/ppsspp.py
cargo run --release --locked --bin simulate > "$OUTPUT/simulation.log" 2>&1
python3 benchmarks/report.py
echo "results/me/index.html"
