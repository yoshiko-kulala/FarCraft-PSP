"""Run the software renderer matrix, retaining per-attempt results including failures."""
import argparse
import json
from pathlib import Path
from subprocess import run
import sys

from run_benchmark import ROOT, SCENES, MODES


def matrix(capture, repeat):
    cases = [(s, "baseline") for s in SCENES if s not in ("hello", "ridge", "arch", "panorama", "stream")]
    cases.extend(("ridge", m) for m in MODES)
    for scene, mode in cases:
        cmd = [sys.executable, ROOT / "tools/automation/run_benchmark.py", "--target", "ppsspp",
               "--scenario", scene, "--mode", mode, "--duration", "1", "--repeat", str(repeat)]
        if capture:
            cmd.append("--capture")
        proc = run(cmd, capture_output=True, text=True)
        if not proc.stdout:
            raise RuntimeError(proc.stderr)
        folder = Path(proc.stdout.splitlines()[0])
        for row in json.loads((folder / "results.json").read_text())["runs"]:
            print(scene, mode, row["result"], folder.name, row["reason"], flush=True)
            yield row, folder / row["run_id"]


def verify_images(runs):
    """Fixed PPSSPP build and software renderer produce deterministic PNGs."""
    reference = {}
    for row, path in runs:
        if row["result"] != "ok":
            continue
        data = (path / "screen.png").read_bytes()
        mode = row["mode"]
        group = ("textured" if row["texture_bytes"] else
                 "565" if mode == "rgb565" else "untextured")
        key = row["scenario"], group
        if reference.setdefault(key, data) != data:
            raise ValueError(f"image mismatch for {key} in {mode}")
    if len(set(reference.values())) != len(reference):
        raise ValueError("different workloads returned identical frames")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--capture", action="store_true")
    parser.add_argument("--repeat", type=int, default=1)
    args = parser.parse_args()
    if args.repeat <= 0:
        parser.error("repeat must be positive")
    runs = list(matrix(args.capture, args.repeat))
    if args.capture:
        verify_images(runs)
    sys.exit(int(any(r["result"] != "ok" for r, _ in runs)))
