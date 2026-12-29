#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/../setup/env.sh"
umask 077
mkdir -p "$LOCAL/hostfs" "$ROOT/results/video"
args=(--stdio --base-port 12000 --host-root "$LOCAL/hostfs" --enable-logs)
if [[ ${PV_INPUT_TEST:-0} == 1 ]]; then
    args+=(--launch-manifest "$LOCAL/input.json")
elif [[ ${PV_LIFECYCLE:-0} == 1 ]]; then
    args+=(--launch-manifest "$LOCAL/lifecycle.json")
elif [[ -f "$LOCAL/launch.json" ]]; then
    args+=(--launch-manifest "$LOCAL/launch.json")
fi
if [[ ${1:-} == --interactive ]]; then
    args+=(--allow-reset --allow-module-control --enable-input --video-dir "$ROOT/results/video")
fi
exec flock -n -F "$LOCAL/client.lock" "$LOCAL/bin/psplink-mcp" "${args[@]}"
