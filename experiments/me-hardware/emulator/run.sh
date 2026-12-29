#!/usr/bin/env bash
# PPSSPP ONLY. No installation target or hardware loader.
set -euo pipefail
source "$(dirname "$0")/../env.sh"
cd "$HW/emulator"
sdk="$ROOT/.local/src/rust-psp"
if [[ ! -d "$sdk/psp" ]]; then
    mkdir -p "$sdk"
    cp -R "$ME_TOOLS/src/overdrivenpotato-rust-psp/psp" "$sdk/"
fi
trial="$BUILD/PPSSPP_ONLY-wire"
mkdir -p "$trial" "$OUT/wire"
export CARGO_TARGET_DIR="$trial/target" RUSTFLAGS="--remap-path-prefix=$ROOT=/farcraft"
export ME_STUB="$trial/boot.bin"
psp-gcc -G0 -c "$ROOT/experiments/media-engine/psp-me-sys/boot.S" -o "$trial/boot.o"
psp-objcopy -O binary -j .text "$trial/boot.o" "$ME_STUB"
cc -Wall -Werror -O2 "$HW/no-network.c" -o "$trial/headless"
cargo psp --release --locked
cp "$CARGO_TARGET_DIR/mipsel-sony-psp/release/hw-wire.prx" "$trial/PPSSPP_ONLY-wire.prx"
for core in jit interpreter; do
    run=$(mktemp -d "$trial/guest.XXXXXX")
    mkdir -p "$run"/{ms/PSP,nand,home,tmp}
    log="$OUT/wire/$core.log"
    (cd "$run"; HOME="$run/home" TMPDIR="$run/tmp" XDG_CONFIG_HOME="$run/home" \
        "$trial/headless" --cpu="$core" --me-core --graphics=software --log --loglevel=4 \
        --memstick="$run/ms" --nand="$run/nand" --timeout-wall=90 "$trial/PPSSPP_ONLY-wire.prx") > "$log" 2>&1
    grep -q 'Media Engine created' "$log"
    grep -q 'sceKernelExitGame' "$log"
    grep '^HW WIRE OK matched=320 near=64 stopped=1' "$log"
    if grep -Eq 'HW WIRE FAIL|E\[ME\]|SIGSEGV' "$log"; then exit 1; fi
done
