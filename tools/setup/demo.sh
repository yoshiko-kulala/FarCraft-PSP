#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/env.sh"
cd "$ROOT"
export FC_SCENE=play FC_SEED=${1:-7} FC_MODE=baseline
for target in psp ppsspp;do
    "$ROOT/tools/setup/build.sh" rust "$target" 1
done
mkdir -p build/demo
cp build/demo-psp/farcraft-psp.prx build/demo/
cp build/demo-ppsspp/EBOOT.PBP build/demo/
PYTHONPATH=tools/automation python3 - <<'PY'
from run_benchmark import ROOT, verify
for folder in ("demo-psp", "demo-ppsspp"):
    verify(ROOT / "build" / folder, "farcraft-psp.prx")
print("build/demo/EBOOT.PBP (XMB), build/demo/farcraft-psp.prx (PSPLink)")
PY
