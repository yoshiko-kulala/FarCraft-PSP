# Source from bash in the dedicated research worktree.
HW=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$HW/../.." && pwd)
PIN=4342b9813ac8f85ba7b7eff0635bfa404237658c
[[ $(git -C "$ROOT" branch --show-current) == research/me-hardware ]] &&
    git -C "$ROOT" merge-base --is-ancestor "$PIN" HEAD || { echo "Wrong worktree" >&2; return 1; }
export ME_TOOLS=${ME_TOOLS:-"$ROOT/../FarCraft-PSP/.local"}
export PSPDEV="$ME_TOOLS/pspdev"
export CARGO_HOME="$ROOT/.local/cargo" CARGO_TARGET_DIR="$ROOT/build/hw/target"
export CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2
export HOME="$ROOT/.local/home" TMPDIR="$ROOT/.local/tmp"
export XDG_CONFIG_HOME="$HOME/config" XDG_CACHE_HOME="$HOME/cache" XDG_DATA_HOME="$HOME/share"
export XDG_STATE_HOME="$HOME/state" XDG_RUNTIME_DIR="$HOME/run"
export PATH="$ME_TOOLS/rustup/toolchains/nightly-2026-12-15-x86_64-unknown-linux-gnu/bin:$PSPDEV/bin:$ME_TOOLS/cargo/bin:$ME_TOOLS/bin:$ME_TOOLS/sys/usr/bin:$PATH"
export LD_LIBRARY_PATH="$ME_TOOLS/sys/usr/lib/x86_64-linux-gnu${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
export PPSSPP_REAL="$ME_TOOLS/AppDir/bin/PPSSPPHeadless"
export OUT="$ROOT/results/hw" BUILD="$ROOT/build/hw"
mkdir -p "$CARGO_HOME" "$BUILD" "$OUT" "$TMPDIR" "$HOME" "$XDG_RUNTIME_DIR" "$ROOT/.local/src"
chmod 700 "$XDG_RUNTIME_DIR"
if [[ ! -d "$CARGO_HOME/registry" ]]; then
    cp -R "$ME_TOOLS/cargo/registry" "$CARGO_HOME/"
fi
