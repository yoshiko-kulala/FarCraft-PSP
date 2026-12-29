#!/usr/bin/env bash
# Optional compile-only compatibility checks. No install or execution.
set -euo pipefail
source "$(dirname "$0")/../env.sh"
src="$ROOT/.local/src"
dest="$BUILD/upstream"
mkdir -p "$dest/include/me-core-mapper" "$dest/include/me-mist"
cp -R "$src/psp-media-engine-custom-core/"{*.h,kernel} "$dest/include/me-core-mapper/"
cp "$src/psp-media-engine-mist/"*.h "$dest/include/me-mist/"
build_project() {
    local name=$1 path=$2
    psp-cmake -G Ninja -S "$src/$path" -B "$dest/$name" \
        -DCMAKE_C_FLAGS="-I$dest/include" -DCMAKE_CXX_FLAGS="-I$dest/include" \
        -DCMAKE_EXE_LINKER_FLAGS="-L$dest/core -L$dest/mist -L$PSPDEV/psp/sdk/lib"
    cmake --build "$dest/$name" -j1
}
build_project core psp-media-engine-custom-core
build_project mist psp-media-engine-mist
build_project poc psp-media-engine-mist/samples/poc-mist
build_project libpspme libpspme
