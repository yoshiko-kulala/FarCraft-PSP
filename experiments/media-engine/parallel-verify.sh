#!/usr/bin/env bash
# PPSSPP ONLY. Work on archived sources inside the research build directory.
set -euo pipefail
source "$(dirname "$0")/env.sh"
dest="$ROOT/results/parallel"
build="$ROOT/build/parallel"
mkdir -p "$build" "$dest"
export ME_TOOLS="$TOOLS"
cd "$LAB/parallel"
build_snapshot() {
    local rev="$1" folder="$2" series="$3" tree
    if [[ "$folder" == base && -f "$dest/base/SHA256SUMS" ]]; then
        (cd "$ROOT"; sha256sum -c "$dest/base/SHA256SUMS")
        return
    fi
    tree=$(mktemp -d "$build/source-$rev-XXXXXX")
    git -C "$ROOT" archive "$rev" -- app engine experiments/media-engine | tar -x -C "$tree"
    # Attribute the binary to the snapshot, even though git sees our worktree.
    sed -i "s/\$(git rev-parse --short HEAD)/$rev/" "$tree/experiments/media-engine/game-build.sh"
    ME_SERIES="$series" "$tree/experiments/media-engine/game-build.sh" me cpu baseline
    mkdir -p "$build/$folder"
    cp -R "$tree/build/$series"/PPSSPP_ONLY-* "$build/$folder/"
    git -C "$ROOT" rev-parse "$rev" > "$build/$folder/revision"
}
if [[ $# == 0 ]]; then
    set -- regression build pc suite variants groups fast fixed columns audit analysis media report verify
fi
for stage in "$@"; do
    echo "PPSSPP ONLY  /  $stage"
    case "$stage" in
        regression) "$LAB/verify.sh" > "$dest/regression.log" 2>&1 ;;
        build)
            build_snapshot 22e91c4 base integration
            build_snapshot 51a2dc1 rev2 parallel
            build_snapshot 4bb6825 ../candidate candidate
            build_snapshot 644263a . parallel
            build_snapshot 0d9edf2 ../groups groups
            build_snapshot 1b9431d ../fixed fixed
            ME_SERIES=columns "$LAB/game-build.sh" me cpu baseline
            ;;
        pc)
            (cd "$LAB"; cargo fmt --check
             cargo test --release --locked --features game > "$dest/tests.log" 2>&1
             cargo test --release --locked --manifest-path "$ROOT/engine/Cargo.toml" --features me-lab > "$dest/engine-lab.log" 2>&1
             cargo run --release --locked --features game --bin parallel > "$dest/host-final.csv" 2> "$dest/host-final.log"
             cargo run --release --locked --features game --bin candidates > "$dest/jobs.csv" 2> "$dest/jobs.log")
            ;;
        suite)
            python3 -u bench.py oldcpu oldme > "$dest/base-suite.log"
            ME_IMAGE=rev2 python3 -u trials.py depth render > "$dest/depth.log"
            ME_IMAGE=../candidate python3 -u bench.py cpu me > "$dest/new-suite.log"
            ME_IMAGE=../candidate python3 -u trials.py quiet settle > "$dest/quiet.log" ;;
        variants) ME_IMAGE=. python3 -u variants.py > "$dest/variants.log" ;;
        groups) ME_IMAGE=../groups python3 -u groups.py > "$dest/groups.log" ;;
        fast)
            ME_IMAGE=../groups python3 -u fast.py > "$dest/fast.log"
            ME_IMAGE=../groups python3 -u control.py > "$dest/control.log" ;;
        fixed)
            ME_IMAGE=../fixed python3 -u fixed.py standard > "$dest/fixed.log"
            ME_IMAGE=../fixed python3 -u fixed.py repeat > "$dest/repeat.log"
            ME_IMAGE=../fixed python3 -u fixed.py interactive > "$dest/interactive.log" ;;
        columns) ME_IMAGE=../columns python3 -u columns.py > "$dest/columns.log"
            python3 -u fixed.py columns > "$dest/columns-interactive.log" ;;
        audit)
            (cd "$LAB/integration"; python3 - <<'PY'
import audit, shutil
audit.out=audit.root/"results/parallel"
for name in ["candidate","parallel","groups","fixed","columns"]:
    audit.build=audit.root/"build"/name
    audit.audit()
    shutil.copyfile(audit.out/"callgraph.txt",audit.out/("pilot-audit.txt" if name=="candidate" else name+"-audit.txt"))
PY
            )
            python3 branch_tables.py
            python3 branch_tables.py columns ;;
        analysis)
            python3 -u analysis.py > "$dest/analysis.log"
            python3 -u additional.py > "$dest/additional.log" ;;
        media)
            export PATH="$TOOLS/ffmpeg/usr/bin:$PATH"
            export LD_LIBRARY_PATH="$TOOLS/ffmpeg/usr/lib/x86_64-linux-gnu:$LD_LIBRARY_PATH"
            python3 -u media.py > "$dest/media.log" ;;
        report) python3 report.py ;;
        verify)
            export PATH="$TOOLS/ffmpeg/usr/bin:$PATH"
            export LD_LIBRARY_PATH="$TOOLS/ffmpeg/usr/lib/x86_64-linux-gnu:$LD_LIBRARY_PATH"
            python3 validate.py
            python3 package.py ;;
        *) echo "Unknown stage $stage" >&2; exit 2 ;;
    esac
done
