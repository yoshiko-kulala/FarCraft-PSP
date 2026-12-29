#!/usr/bin/env bash
# PPSSPP ONLY. Snapshots stay below build/. Restrict to the research branch.
set -euo pipefail
source "$(dirname "$0")/env.sh"
export ME_TOOLS="$TOOLS" ME_RUNS="${ME_RUNS:-2}"
dest="$ROOT/results/budget"
mkdir -p "$ROOT/build/parallel" "$dest"
export PATH="$TOOLS/ffmpeg/usr/bin:$PATH"
export LD_LIBRARY_PATH="$TOOLS/ffmpeg/usr/lib/x86_64-linux-gnu:$LD_LIBRARY_PATH"
cd "$LAB/budget"
snapshot(){
    local rev="$1" image="$2" series="$3" tree
    shift 3
    tree=$(mktemp -d "$ROOT/build/src-$rev-XXXXXX")
    git -C "$ROOT" archive "$rev" -- app engine experiments/media-engine | tar -x -C "$tree"
    sed -i "s/\$(git rev-parse --short HEAD)/$rev/" "$tree/experiments/media-engine/game-build.sh"
    ME_SERIES="$series" "$tree/experiments/media-engine/game-build.sh" "$@" >"$dest/$image-build.log" 2>&1
    mkdir -p "$ROOT/build/$image"
    cp -R "$tree/build/$series"/PPSSPP_ONLY-* "$ROOT/build/$image/"
    git -C "$ROOT" rev-parse "$rev" > "$ROOT/build/$image/revision"
}
if (( $# == 0 ));then
    set -- regression build pc runs audit analysis media report verify
fi
for stage in "$@"; do
    echo "PPSSPP ONLY / $stage"
    case "$stage" in
    regression) "$LAB/verify.sh" > "$dest/regression.log" 2>&1 ;;
    build)
        snapshot 0033cbf ref29 columns me cpu
        snapshot 4897d94 budget budget me
        snapshot cc291a0 flight flight me
        snapshot b2bd482 reserve reserve me cpu baseline
        snapshot 3031db6 stitch stitch me
        snapshot b985892 rim rim me
        snapshot 2e0230d reserve41 reserve41 me cpu baseline
        ;;
    pc)
        (cd "$LAB"; cargo fmt --check
         cargo test --release --locked --features game > "$dest/final-tests.log" 2>&1
         cargo test --release --locked --manifest-path "$ROOT/engine/Cargo.toml" --features me-lab >> "$dest/final-tests.log" 2>&1
         cargo run --release --locked --features game --bin routes > "$dest/routes.csv" 2>"$dest/routes.log"
         cargo run --release --locked --features game --bin publish > "$dest/components.csv" 2>"$dest/components.log") ;;
    runs)
        python3 reference.py
        python3 -u sweep.py cause budget > "$dest/sweep.log"
        for task in capacity graphics modes stitch rim soak range_cpu confirm controls; do
            python3 -u "$task.py" > "$dest/$task-series.log"
        done ;;
    audit) (cd "$LAB/integration"; python3 -c 'import audit; audit.out=audit.root/"results/budget"; audit.build=audit.root/"build/reserve41"; audit.audit()') ;;
    analysis)
        python3 analysis.py
        python3 -u pixels.py ;;
    media) python3 -u movies.py ;;
    report) python3 report.py ;;
    verify) python3 verify.py ;;
    *) echo "Unknown step $stage" >&2; exit 2;;
    esac
done
