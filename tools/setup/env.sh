# shellcheck shell=bash
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
LOCAL=$ROOT/.local
export PSPDEV=$LOCAL/pspdev RUSTUP_HOME=$LOCAL/rustup CARGO_HOME=$LOCAL/cargo
export PATH="$LOCAL/bin:$PSPDEV/bin:$CARGO_HOME/bin:$LOCAL/sys/usr/bin:$PATH"
HOST=$LOCAL/sys/usr
LIB=$HOST/lib/x86_64-linux-gnu
export LD_LIBRARY_PATH="$LIB${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
export PKG_CONFIG_PATH="$LIB/pkgconfig:$HOST/share/pkgconfig"
export LIBRARY_PATH="$LIB"
