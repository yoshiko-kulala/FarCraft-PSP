# shellcheck shell=bash
LAB=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$LAB/../.." && pwd)
[[ $(git -C "$ROOT" branch --show-current) == research/media-engine ]] || {
    echo "research/media-engine worktree required" >&2
    return 1
}
TOOLS=${ME_TOOLS:-"$ROOT/../FarCraft-PSP/.local"}
export PSPDEV="$TOOLS/pspdev"
export CARGO_HOME="$ROOT/.local/cargo" CARGO_TARGET_DIR="$ROOT/build/me/target"
export CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2
export HOME="$ROOT/.local/home" TMPDIR="$ROOT/.local/tmp"
export XDG_CONFIG_HOME="$HOME/config" XDG_CACHE_HOME="$HOME/cache" XDG_DATA_HOME="$HOME/share"
export XDG_STATE_HOME="$HOME/state" XDG_RUNTIME_DIR="$HOME/run"
export PATH="$TOOLS/rustup/toolchains/nightly-2026-12-15-x86_64-unknown-linux-gnu/bin:$PSPDEV/bin:$TOOLS/cargo/bin:$TOOLS/bin:$TOOLS/sys/usr/bin:$PATH"
export LD_LIBRARY_PATH="$TOOLS/sys/usr/lib/x86_64-linux-gnu${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
export HEADLESS="$TOOLS/AppDir/bin/PPSSPPHeadless"
export OUTPUT="$ROOT/results/me" BUILD="$ROOT/build/me"
mkdir -p "$CARGO_HOME" "$BUILD" "$OUTPUT" "$TMPDIR" "$HOME" "$XDG_RUNTIME_DIR"
chmod 700 "$XDG_RUNTIME_DIR"
if [[ ! -d "$CARGO_HOME/registry" ]]; then
    cp -R "$TOOLS/cargo/registry" "$CARGO_HOME/"
fi
