#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/env.sh"
cd "$LAB/samples/rust"
sdk="$ROOT/.local/src/rust-psp"
if [[ ! -d "$sdk/psp" ]]; then
    mkdir -p "$sdk"
    cp -R "$TOOLS/src/overdrivenpotato-rust-psp/psp" "$sdk/"
fi
export PATH="$TOOLS/cargo/bin:$PATH"
# Prefer the pinned compiler over rustup shims and use cargo-psp's pack-pbp.
export PATH="$TOOLS/rustup/toolchains/nightly-2026-12-15-x86_64-unknown-linux-gnu/bin:$PATH"
export RUSTFLAGS="--remap-path-prefix=$ROOT=/farcraft"
psp-gcc -G0 -c "$LAB/psp-me-sys/boot.S" -o "$BUILD/stub.o"
psp-objcopy -O binary -j .text "$BUILD/stub.o" "$BUILD/stub.bin"
export ME_STUB="$BUILD/stub.bin"
cargo psp --release --locked "$@"
elf="$CARGO_TARGET_DIR/mipsel-sony-psp/release/me-rust"
psp-objdump -dC "$elf" > "$BUILD/me-rust.asm"
psp-readelf -Ah "$elf" > "$BUILD/rust-abi.txt"
if [[ "$*" == *stream* ]]; then
    cp "$elf.prx" "$BUILD/stream.prx"
else
    cp "$elf.prx" "$BUILD/me-rust.prx"
fi
