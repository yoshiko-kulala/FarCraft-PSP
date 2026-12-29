#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/env.sh"
export LAB
cd "$BUILD"
make -j2 -f "$LAB/samples/Makefile"
psp-objdump -dr me-lab.elf > me-lab.asm
psp-readelf -Ah me-lab.elf > abi.txt
