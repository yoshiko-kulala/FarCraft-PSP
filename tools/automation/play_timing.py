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
