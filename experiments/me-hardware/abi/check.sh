#!/usr/bin/env bash
# Offline compiler inspection only. NOT TESTED ON HARDWARE / DO NOT DEPLOY.
set -euo pipefail
SRC=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$SRC/../../.." && pwd)
cd "$ROOT"
[[ $(git branch --show-current) == research/me-hardware ]]
TOOLS="${ME_TOOLS:-$ROOT/../FarCraft-PSP/.local}"
PSPDEV="$TOOLS/pspdev"
TC="$TOOLS/rustup/toolchains/nightly-2026-12-15-x86_64-unknown-linux-gnu"
WORK="$ROOT/.local/abi"
B="$ROOT/build/hw/abi"
OUT="$ROOT/results/hw/abi"
export PATH="$TC/bin:$PSPDEV/bin:$TOOLS/bin:$TOOLS/sys/usr/bin:$PATH" LD_LIBRARY_PATH="$TOOLS/sys/usr/lib/x86_64-linux-gnu${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" PSPDEV
export RUSTUP_HOME="$WORK/rustup" HOME="$WORK/home" CARGO_HOME="$WORK/cargo" CARGO_TARGET_DIR="$B/target" TMPDIR="$WORK/tmp" CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=2
export XDG_CONFIG_HOME="$HOME/config" XDG_CACHE_HOME="$HOME/cache" XDG_STATE_HOME="$HOME/state" XDG_DATA_HOME="$HOME/data"
mkdir -p "$HOME" "$CARGO_HOME" "$CARGO_TARGET_DIR" "$TMPDIR" "$OUT"
cd "$B"
if [[ ! -d "$CARGO_HOME/registry" ]]; then
    cp -R "$TOOLS/cargo/registry" "$CARGO_HOME/"
fi
export ROOT SRC OUT B
export LC_ALL=C PYTHONDONTWRITEBYTECODE=1
export RUSTFLAGS="--remap-path-prefix=$ROOT=/farcraft"
python3 "$SRC/build.py" "$@"
