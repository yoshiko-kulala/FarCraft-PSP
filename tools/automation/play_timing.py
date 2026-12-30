"""Check the PPSSPP interactive frame log and retain one row per swap interval."""
import csv
import json
from math import ceil
from statistics import median

from metrics import cadence

FIELDS = (
    "index", "segment", "tick", "vblanks", "elapsed_us", "cpu_us", "ge_wait_us",
    "vblank_us", "swap_us", "horizon_us", "guard_us", "terrain_faces", "terrain_calls",
    "pending", "fallback", "center_miss", "rejected", "chunk_x", "chunk_z",
    "x_bits", "y_bits", "z_bits", "yaw_bits", "pitch_bits", "buttons",
)


def parse_play(text, renderer):
    rows = []
    end = None
    for line in text.splitlines():
        fields = line.split()
        if fields[:2] == ["FC", "PLAY"]:
            row = dict(zip(FIELDS, map(int, fields[2:]), strict=True))
            if (end is not None or row["index"] != len(rows)
                    or min(row.values()) < 0 or max(row.values()) >= 2**32
                    or not row["segment"] or not row["elapsed_us"]
                    or row["center_miss"] > 1 or row["buttons"] > 65535
                    or row["fallback"] > 169 or row["pending"] > 169):
                raise ValueError("bad play interval")
            if rows and (row["segment"] < rows[-1]["segment"] or (
                    row["segment"] == rows[-1]["segment"] and row["tick"] < rows[-1]["tick"])):
                raise ValueError("play intervals out of order")
            if (sum(row[k] for k in ("cpu_us", "ge_wait_us", "vblank_us", "swap_us")) != row["elapsed_us"]
                    or row["horizon_us"] + row["guard_us"] > row["cpu_us"]):
                raise ValueError("invalid timing components")
            for key in ("chunk_x", "chunk_z"):
                if row[key] >= 2**31:
                    row[key] -= 2**32
            rows.append(row)
        elif fields[:2] == ["FC", "INTERVALS"]:
            if end is not None:
                raise ValueError("duplicate play summary")
            end = fields[2:]
    if not rows or end != [renderer, str(len(rows)), "0"]:
        raise ValueError("wrong renderer, missing or dropped play intervals")
    return rows


def summary(rows):
    n = len(rows)
    out = {k: sum(row[k] for row in rows) for k in (
        "elapsed_us", "cpu_us", "ge_wait_us", "vblank_us", "swap_us", "vblanks",
        "center_miss", "pending", "fallback")}
    durations = sorted(row["elapsed_us"] for row in rows)
    slow = durations[-ceil(n/100):]
    horizon = [r["horizon_us"] + r["guard_us"] for r in rows]
    out.update(frames=n, segments=len({r["segment"] for r in rows}),
               fps=n*1e6/out["elapsed_us"], low_1pct_fps=len(slow)*1e6/sum(slow),
               median_ms=median(durations)/1000, p95_ms=durations[ceil(n*.95)-1]/1000,
               p99_ms=durations[ceil(n*.99)-1]/1000,
               peak_work_us=max(r["cpu_us"]+r["ge_wait_us"] for r in rows),
               peak_fallback=max(r["fallback"] for r in rows),
               peak_rejected=max(r["rejected"] for r in rows),
               peak_horizon_us=max(horizon), over_500us=sum(t>500 for t in horizon),
               missed_vblanks=sum(max(0, r["vblanks"]-1) for r in rows))
    out.update(cadence(out))
    return out


def save_play(dest, name, log, renderer, digest):
    rows = parse_play(log.decode(), renderer)
    with (dest / f"{name}.csv").open("w", newline="") as f:
        writer = csv.DictWriter(f, fieldnames=FIELDS)
        writer.writeheader()
        writer.writerows(rows)
    totals = dict(summary(rows), renderer=renderer, sha256=digest, target="ppsspp")
    (dest / f"{name}.json").write_text(json.dumps(totals, indent=2) + "\n")
    print(name, "active intervals", totals["frames"], "misses", totals["missed_vblanks"], flush=True)


# Only the segment containing the requested action is comparable. The
# first island opens at a different time when generation is faster.
WINDOWS = {"archive": (2, 3), "workshop": (2, 3), "race-impact": (2, 3),
           "race": (3, 4), "race-resume": (2, 3), "race-best": (2, 2)}


def focus(name, rows):
    segment, count = WINDOWS[name]
    if {r["segment"] for r in rows} != set(range(1, count + 1)):
        raise ValueError(f"unexpected menu transitions for {name}")
    return [r for r in rows if r["segment"] == segment]


def paired_views(left, right):
    """One-to-one matching without interpolating skipped ticks or positions."""
    from collections import Counter

    def keys(rows, fields):
        t0 = rows[0]["tick"]
        return Counter((r["tick"] - t0, *(r[k] for k in fields)) for r in rows)

    def common(fields):
        return (keys(left, fields) & keys(right, fields)).total()

    view = ("chunk_x", "chunk_z", "x_bits", "y_bits", "z_bits", "yaw_bits", "pitch_bits", "buttons")
    counts = ("terrain_faces", "terrain_calls", "fallback", "pending")
    return {"left": len(left), "right": len(right), "same_view": common(view),
            "same_view_and_counts": common(view + counts)}


def read_play(folder, name):
    meta = json.loads((folder / f"{name}.json").read_text())
    trace = (folder / f"{name}.log").read_text()
    if ("FC EXIT" not in trace.splitlines() or meta["renderer"] not in ("stable", "splice-quads")
            or ("FC PREVIEW QUADS" in trace.splitlines()) != (meta["renderer"] == "splice-quads")):
        raise ValueError("wrong renderer or no clean exit")
    rows = parse_play(trace, meta["renderer"])
    if meta.get("target") != "ppsspp" or meta != dict(
            summary(rows), target="ppsspp", renderer=meta["renderer"], sha256=meta["sha256"]):
        raise ValueError("unexpected play report")
    with (folder / f"{name}.csv").open(newline="") as f:
        data = csv.DictReader(f)
        if (data.fieldnames != list(FIELDS)
                or rows != [{k: int(v) for k, v in row.items()} for row in data]):
            raise ValueError("CSV differs from the play log")
    return focus(name, rows), meta


def compare_play(name, left, right):
    x, a = read_play(left, name)
    y, b = read_play(right, name)

    def describe(rows, meta):
        return dict(summary(rows), renderer=meta["renderer"], sha256=meta["sha256"],
                    start_tick=rows[0]["tick"], end_tick=rows[-1]["tick"])

    return dict(scene=name, segment=WINDOWS[name][0], before=describe(x, a),
                after=describe(y, b), paired=paired_views(x, y))


if __name__ == "__main__":
    import argparse
    from pathlib import Path

    cli = argparse.ArgumentParser(description="Compare active PPSSPP intervals between menu visits")
    cli.add_argument("scene", choices=WINDOWS)
    cli.add_argument("before", type=Path)
    cli.add_argument("after", type=Path)
    args = cli.parse_args()
    print(json.dumps(compare_play(args.scene, args.before, args.after), indent=2))
