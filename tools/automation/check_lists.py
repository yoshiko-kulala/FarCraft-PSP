"""Guard against rendering a valid-looking HUD over missing fixed terrain."""
import json
from pathlib import Path
import subprocess
import sys


def main():
    reference = None
    for mode in ("direct", "linear", "buffered", "pipeline"):
        command = [sys.executable, Path(__file__).with_name("run_benchmark.py"),
                   "--target", "ppsspp", "--scenario", "walk", "--view", "fixed",
                   "--duration", "2", "--capture", "--renderer", mode]
        result = subprocess.check_output(command, text=True)
        folder = Path(result.splitlines()[0])
        print(mode, folder, flush=True)
        run = next(folder.glob("*/result.json"))
        data = json.loads(run.read_text())
        state = (data["frames"], data["sum_faces_per_frame"], data["sum_calls_per_frame"],
                 run.with_name("screen.png").read_bytes())
        if reference is None:
            reference = state
        elif state != reference:
            raise ValueError(f"{mode} does not reproduce direct terrain")
        print(data["fps"], data["recorded_list_bytes"], flush=True)


if __name__ == "__main__":
    main()
