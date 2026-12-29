#!/usr/bin/env bash
# PPSSPP ONLY. Run CPU and ME builds serially.
set -euo pipefail
source "$(dirname "$0")/env.sh"
cd "$ROOT/app"
sdk="$ROOT/.local/src/overdrivenpotato-rust-psp"
if [[ ! -d "$sdk/psp" ]]; then
    mkdir -p "$sdk"
    cp -R "$TOOLS/src/overdrivenpotato-rust-psp/psp" "$sdk/"
fi
export PV_CAPTURE=0 PV_SECONDS=5 PV_LINK=0 PV_RUN=integration PV_BUILD=PPSSPP_ONLY PV_GIT="$(git rev-parse --short HEAD)"
export FC_SCENE=play FC_SEED=7 FC_MODE=baseline FC_RADIUS=6 FC_FAR=512 FC_BUDGET=14 FC_VIEW=full FC_RENDER=stable
export PATH="$TOOLS/rustup/toolchains/nightly-2026-12-15-x86_64-unknown-linux-gnu/bin:$TOOLS/cargo/bin:$PATH"
export RUSTFLAGS="--remap-path-prefix=$ROOT=/farcraft"
case "${ME_SERIES:-integration}" in
    integration|parallel|candidate|groups|fixed|columns|budget|flight|reserve|stitch|rim|reserve41) series=${ME_SERIES:-integration} ;;
    *) exit 2 ;;
esac
export CARGO_TARGET_DIR="$ROOT/build/$series/target"
export ME_STUB="$ROOT/build/$series/stub.bin"
mkdir -p "$ROOT/build/$series" "$ROOT/results/$series"
psp-gcc -G0 -c "$LAB/psp-me-sys/boot.S" -o "$ME_STUB.o"
psp-objcopy -O binary -j .text "$ME_STUB.o" "$ME_STUB"
for variant in "${@:-me}"; do
    case "$variant" in
        cpu) flags=(--features lab);;
        me) flags=(--features me-game);;
        baseline) flags=();;
        *) exit 2;;
    esac
    out="$ROOT/build/$series/PPSSPP_ONLY-$variant"
    mkdir -p "$out"
    cargo psp --release --locked "${flags[@]}" > "$ROOT/results/$series/$variant-build.log" 2>&1
    elf="$CARGO_TARGET_DIR/mipsel-sony-psp/release/farcraft-psp"
    psp-objdump -dC "$elf" > "$out/disassembly.txt"
    psp-readelf -Ah "$elf" > "$out/abi.txt"
    cp "$elf.prx" "$out/PPSSPP_ONLY.prx"
    mksfoex -d MEMSIZE=1 -s DISC_ID=FCRT00008 "FarCraft $variant PPSSPP ONLY" "$out/PARAM.SFO"
    "$PSPDEV/bin/pack-pbp" "$out/EBOOT.PBP" "$out/PARAM.SFO" NULL NULL NULL NULL NULL "$out/PPSSPP_ONLY.prx" NULL
done
