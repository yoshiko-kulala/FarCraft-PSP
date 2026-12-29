#!/usr/bin/env bash
# PPSSPP ONLY. No existing sticks, no PSPLink, no ME.
set -euo pipefail
source "$(dirname "$0")/../env.sh"
d="$BUILD/PPSSPP_ONLY-parent"
sdk=$(psp-config --pspsdk-path)
mkdir -p "$d" "$OUT/parent"
cd "$d"
cc -O2 -Werror -Wall "$HW/no-network.c" -o headless
psp-gcc -Os -Wall -Wextra -Werror -nostdlib -G0 -I"$sdk/include" -L"$sdk/lib" \
    -Wl,-q,-T"$sdk/lib/linkfile.prx" -Wl,-zmax-page-size=128 "$HW/emulator/parent.c" \
    "$sdk/lib/prxexports.o" -lpspmodinfo -lpspuser -o parent.elf
psp-fixup-imports parent.elf
psp-prxgen parent.elf PPSSPP_ONLY-parent.prx
for cpu in jit interpreter; do
    run=$(mktemp -d "$d/guest.XXXXXX")
    mkdir -p "$run"/{home,tmp,nand,ms/PSP}
    cp "$BUILD/candidates/DO_NOT_DEPLOY/HW-T00/HW-T00_CPU_ONLY_DO_NOT_DEPLOY.prx" "$run/ms/probe.prx"
    log="$OUT/parent/$cpu.log"
    (cd "$run"; HOME="$run/home" TMPDIR="$run/tmp" XDG_CONFIG_HOME="$run/home" \
        "$d/headless" --cpu="$cpu" --me-core=false --graphics=software --log --loglevel=4 \
        --memstick="$run/ms" --nand="$run/nand" --timeout-wall=25 "$d/PPSSPP_ONLY-parent.prx") > "$log" 2>&1
    grep '^HLE ' "$log"
    grep -q '^HLE PARENT END' "$log"
    if grep -Eq 'Media Engine created|SIGSEGV' "$log"; then exit 1; fi
done
