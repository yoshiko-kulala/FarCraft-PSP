#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/../setup/env.sh"
umask 077
mkdir -p "$LOCAL/hostfs"
cd "$LOCAL/hostfs"
[[ "$(pwd -P)" == "$LOCAL/hostfs" ]] || exit 1
# All eight default drives inherit cwd. Do not use -g (global bind).
exec flock -n "$LOCAL/bridge.lock" "$LOCAL/bin/usbhostfs_pc" -b 12000 "$PWD"
