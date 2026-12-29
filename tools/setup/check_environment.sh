#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/env.sh"
cd "$ROOT"
. /etc/os-release
echo "$PRETTY_NAME $(uname -rm)"
lscpu | grep -E 'Model name|^CPU\(s\)' || true
free -h
df -h .
for tool in git gcc g++ make cmake ninja python3 rustc cargo zig psp-gcc psp-g++ codex; do
    if command -v "$tool" >/dev/null; then
        if [[ $tool == zig ]]; then zig version; else "$tool" --version | sed -n '1p'; fi
    else echo "$tool 未導入"; fi
done
for tool in psp-config psp-cmake psp-prxgen pack-pbp cargo-psp usbhostfs_pc pspsh psplink-mcp; do
    command -v "$tool" || echo "$tool 未導入"
done
if [[ -f $PSPDEV/build.txt ]]; then grep -E '^(pspsdk|pspdev) ' "$PSPDEV/build.txt"; fi
if [[ -x $LOCAL/squashfs-root/bin/PPSSPPHeadless ]]; then
    "$LOCAL/squashfs-root/bin/PPSSPPHeadless" --version
fi
if command -v pkg-config >/dev/null; then pkg-config --modversion libusb-1.0 || true; fi
if command -v codex >/dev/null; then codex mcp list | awk '{print $1}'; fi
python3 tools/device/status.py
