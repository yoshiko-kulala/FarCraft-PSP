"""Guard against rendering a valid-looking HUD over missing terrain."""
import argparse
import json
from pathlib import Path
import subprocess
import sys


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--scene", choices=("fixed", "high", "coast", "build", "walk"), default="fixed")
    args = parser.parse_args()
    cases = ("paced", "staged", "ahead")
    options = ["--scenario", args.scene]
    if args.scene == "fixed":
        options = ["--scenario", "walk", "--view", "fixed"]
        cases = ("direct", "linear", "buffered", "pipeline")
    elif args.scene in ("high", "coast"):
        options = ["--scenario", "glide", "--mode", args.scene]
    reference = None
    for mode in cases:
        command = [sys.executable, Path(__file__).with_name("run_benchmark.py"),
                   "--target", "ppsspp", *options,
                   "--duration", "2", "--capture", "--renderer", mode]
        result = subprocess.check_output(command, text=True)
        folder = Path(result.splitlines()[0])
        print(mode, folder, flush=True)
        run = next(folder.glob("*/result.json"))
        data = json.loads(run.read_text())
        keys = ["frames", "sum_faces", "sum_calls"]
        if args.scene != "fixed":
            keys += ["ticks", "player_x", "player_y", "player_z", "sum_vertices",
                     "sum_pending", "sum_fallback", "generated", "switches", "writeback_bytes"]
        if data["center_misses"] or data["rejected"]:
            raise ValueError(f"{mode} lost terrain")
        state = {key: data[key] for key in keys}
        state["pixels"] = run.with_name("screen.png").read_bytes()
        if reference is None:
            reference = state
        elif state != reference:
            changed = [k for k in state if state[k] != reference[k]]
            raise ValueError(f"{mode} differs from {cases[0]} in {changed}")
        print(data["fps"], data["recorded_list_bytes"], flush=True)


if __name__ == "__main__":
    main()
