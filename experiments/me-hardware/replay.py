"""Run the pinned PPSSPP ONLY control, independently of the hardware candidates."""
import os
from pathlib import Path
import re
import sys

tree = Path(os.environ["BUILD"]) / "me41"
sys.path.insert(0, str(tree / "experiments/media-engine/budget"))
import sweep
import metrics

sweep.out = metrics.out = Path(os.environ["OUT"]) / "replay"
cases = [
    dict(name=f"{v}-{d}-{ms}", series="reserve41", v=v, d=d,
         draw=96 if v == "me" else 0, slots=2 if d == 512 else 130,
         opt=(19 if ms else 3) if v == "me" else 2, extra=ms)
    for v, ms in (("me", 0), ("me", 3), ("cpu", 0))
    for d in (512, 1024, 2048)
]
sweep.pool(cases)
summary = []
camera = None
for case in cases:
    name = case["name"]
    rows = metrics.read(name)
    path = [tuple(row[k] for k in ("x", "y", "z", "yaw", "pitch")) for row in rows]
    assert len(rows) == 495
    if camera is None:
        camera = path
    assert camera == path, name
    msg = (metrics.out / (name + ".log")).read_text(errors="replace")
    end = next(line for line in msg.splitlines() if line.startswith("LAB END"))
    counts = dict(re.findall(r"(\w+)=(\d+)", end))
    normal = metrics.normal(rows)
    summary.append([name, len(normal), *metrics.summary(r["frame"] for r in normal),
                    sum(r["slow"] for r in normal), sum(r["slow"] for r in rows),
                    max(r["memory"] for r in rows), sum(r["gaps"] for r in rows),
                    sum(r["stale"] for r in rows), counts["sent"], counts["done"],
                    counts["pending"], counts["errors"], counts["stopped"]])
    print(name, end, summary[-1])
metrics.write("games", "PPSSPP_ONLY n mean median p95 p99 max slow all_slow memory gaps stale sent done pending errors stopped", summary)

# Optional separate rendered trials. Never mix capture timings with quiet measurements.
if os.environ.get("RGB") == "1":
    import quality
    import stats
    quality.out = stats.out = metrics.out
    frames = []
    for d in (512, 1024, 2048):
        group = [dict(x, name="rgb-"+x["name"], capture=True) for x in cases
                 if x["d"] == d and not x["extra"]]
        sweep.pool(group)
        for x in group:
            track = [tuple(row[k] for k in ("x", "y", "z", "yaw", "pitch"))
                     for row in metrics.read(x["name"])]
            assert track == camera
        frames.append(quality.compare(f"rgb-cpu-{d}-0", f"rgb-me-{d}-0", str(d)))
    metrics.write("rgb", "m n changed pixels horizon middle foot center strong final", frames)
