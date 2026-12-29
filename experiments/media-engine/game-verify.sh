#!/usr/bin/env bash
# PPSSPP ONLY. All captures are from isolated emulated memory sticks.
set -euo pipefail
source "$(dirname "$0")/env.sh"
cd "$LAB"
dest="$ROOT/results/integration"
mkdir -p "$dest"
if [[ $# == 0 ]]; then
    set -- regression build pc buttons tour stress range batch extended report
fi
for part in "$@"; do
    echo "PPSSPP ONLY  /  $part"
    case "$part" in
        regression) ./verify.sh > "$dest/regression.log" 2>&1 ;;
        build) ./game-build.sh me cpu baseline > "$dest/build.log" 2>&1 ;;
        pc)
            cargo fmt --check
            cargo fmt --manifest-path "$ROOT/app/Cargo.toml" --check
            cargo test --release --locked --features game > "$dest/tests.log" 2>&1
            cargo run --release --locked --features game --bin continuous > "$dest/pc.csv" 2> "$dest/pc.log"
            ;;
        buttons|extended) python3 -u "integration/$part.py" > "$dest/$part.log" 2>&1 ;;
        tour|stress|range|batch) python3 -u integration/suite.py "$part" > "$dest/suite-$part.log" 2>&1 ;;
        report)
            python3 integration/audit.py
            python3 integration/metrics.py
            python3 integration/temporal.py > "$dest/temporal.log"
            python3 integration/extended.py results
            export PATH="$TOOLS/ffmpeg/usr/bin:$PATH"
            export LD_LIBRARY_PATH="$TOOLS/ffmpeg/usr/lib/x86_64-linux-gnu:$LD_LIBRARY_PATH"
            python3 integration/media.py
            python3 integration/report.py
            echo "results/integration/index.html"
            ;;
        *) echo "Unknown stage: $part" >&2; exit 2 ;;
    esac
done
