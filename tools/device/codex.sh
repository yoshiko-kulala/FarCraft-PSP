#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
command_path=$(python3 -c 'import json,os;print(json.dumps(os.path.abspath("tools/device/mcp.sh")))')
exec codex -c "mcp_servers.psplink.command=$command_path" \
    -c 'mcp_servers.psplink.args=["--interactive"]' \
    -c 'mcp_servers.psplink.tool_timeout_sec=35' "$@"
