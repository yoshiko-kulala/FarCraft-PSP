"""Check the PPSSPP interactive frame log and retain one row per swap interval."""
import csv
import json
from math import ceil
from statistics import median
from struct import pack, unpack

from metrics import cadence

EDIT_PREVIEWS = ("cycle", "fair", "bank", "batch", "initial")

FIELDS = (
    "index", "segment", "tick", "vblanks", "elapsed_us", "cpu_us", "ge_wait_us",
    "vblank_us", "swap_us", "horizon_us", "guard_us", "terrain_faces", "terrain_calls",
    "pending", "fallback", "center_miss", "rejected", "chunk_x", "chunk_z",
    "x_bits", "y_bits", "z_bits", "yaw_bits", "pitch_bits", "buttons",
)


def check_preview(trace, renderer):
    markers = [line for line in trace.splitlines() if line.startswith("FC PREVIEW ")]
    expected = ["FC PREVIEW " + renderer.upper()] if renderer in EDIT_PREVIEWS else []
    if renderer == "splice-quads":
        expected = ["FC PREVIEW QUADS"]
    if markers != expected:
        raise ValueError("wrong or duplicate PBP variant")


def recall_counts(text):
    rows = [line.split()[2:] for line in text.splitlines() if line.startswith("FC RECALLED ")]
    if len(rows) != 1 or len(rows[0]) != 2:
        raise ValueError("missing or duplicate reuse counts")
    hits, generated = map(int, rows[0])
    if not 0 <= hits <= generated < 2**32:
        raise ValueError("inconsistent mesh reuse")
    return hits, generated


LAVA_REUSE = ("spare", "bank", "batch", "rim", "tone", "hue", "current", "streams", "falls")


def lava_reuse(trace, expected):
    """Read final-stream counters, separately from per-swap samples."""
    lines = trace.splitlines()
    data = [s.split()[3:] for s in lines if s.startswith("FC LAVA REUSE")]
    if not data and expected is None:
        return None
    if (expected not in LAVA_REUSE or len(data) != 1 or len(data[0]) != 3
            or data[0][0] != expected or lines.count("FC LAVA LIGHT") != 1
            or lines.count("FC LAVA BOUNDS") != 1 or lines.count("FC EDIT PREFIX") != 1):
        raise ValueError("unexpected lit mesh reuse mode")
    peak, history = map(int, data[0][1:])
    if not 0 < peak < 2**32 or not 0 <= history < 2**32:
        raise ValueError("invalid lit mesh storage")
    return (*recall_counts(trace), peak, history)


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
WINDOWS = {"quarry": (2, 3), "archive": (2, 3), "foundry": (2, 3), "cutters": (2, 3), "workshop": (2, 3), "race-impact": (2, 3),
           "race": (3, 4), "race-resume": (2, 3), "race-best": (2, 2)}

# The first launch opens the pack to make the pail, the second already
# has the full pail selected. Compare only the interval containing R.
for liquid in ("water", "lava", "roof-lava", "lava-bend", "lava-drop"):
    WINDOWS[f"{liquid}-fill"] = (3, 4)
    WINDOWS[f"{liquid}-pour"] = (2, 3)


def focus(name, rows):
    segment, count = WINDOWS[name]
    if {r["segment"] for r in rows} != set(range(1, count + 1)):
        raise ValueError(f"unexpected menu transitions for {name}")
    active = [r for r in rows if r["segment"] == segment]
    if name.endswith(("-fill", "-pour")):
        held = [i for i, r in enumerate(active) if r["buttons"] & 512]
        if not held or held[-1] - held[0] + 1 != len(held):
            raise ValueError("expected one held R in the bucket segment")
    return active


def quarry_delays(rows, reference=None):
    """Check every presented view, including changes between screenshots."""
    # A light-only variant may never drain the queue outside the camera.
    # In that case require a clean run of the same geometry and time span.
    if reference is not None:
        if (not reference or not rows or quarry_delays(reference)
                or (reference[0]["tick"], reference[-1]["tick"]) != (rows[0]["tick"], rows[-1]["tick"])):
            raise ValueError("invalid quarry control")
    # The PC replay checks the alternation every six ticks. Learn the face
    # counts from settled frames, never the transition.
    settled = [set(), set()]
    phases = set()
    for r in rows:
        phases.add(r["tick"] // 6)
        if r["center_miss"] or r["fallback"] or r["rejected"]:
            raise ValueError("incomplete quarry geometry")
    for r in rows if reference is None else reference:
        phase, age = divmod(r["tick"], 6)
        if age >= 2 and not r["pending"]:
            settled[phase % 2].add(r["terrain_faces"])
    if (not phases or len(phases) != max(phases)-min(phases)+1
            or any(len(s) != 1 for s in settled) or settled[0] == settled[1]):
        raise ValueError("ambiguous quarry phases")
    return [r["tick"] for r in rows
            if r["terrain_faces"] not in settled[r["tick"] // 6 % 2]]


def quarry_tail(rows, aligned, control):
    """Check an extra swap against a second run ending on the exact control tick."""
    if (not aligned or not control or len(rows) != len(aligned) + 1 or rows[:-1] != aligned
            or rows[-1]["tick"] != aligned[-1]["tick"] + 1):
        raise ValueError("expected identical prefix and exactly one extra tick")
    if quarry_delays(aligned, control):
        raise ValueError("delayed swap in aligned quarry")
    # Use the same two settled counts even for a phase that starts on
    # the final swap. Never use the unverified last frame as its own oracle.
    face_counts = {r["tick"] // 6 % 2: r["terrain_faces"] for r in control}
    last = rows[-1]
    if last["terrain_faces"] != face_counts[last["tick"] // 6 % 2]:
        raise ValueError("wrong geometry in final phase")
    return quarry_delays(rows)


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
    if "FC EXIT" not in trace.splitlines() or meta["renderer"] not in ("stable", "splice-quads", *EDIT_PREVIEWS):
        raise ValueError("wrong renderer or no clean exit")
    check_preview(trace, meta["renderer"])
    if meta["renderer"] in EDIT_PREVIEWS:
        recall_counts(trace)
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


EDIT_TIMES = (-24, 0, 17, 34, 51, 68, 85, 102, 119)


def edit_responses(name, folder, rows):
    """Report when each fixed-view edit settles, without inferring display latency."""
    masks = {"archive": (512,), "workshop": (256, 256)}
    actions = [(i, r["buttons"]) for i, r in enumerate(rows)
               if i and not rows[i-1]["buttons"] and r["buttons"] in (256, 512)]
    if tuple(b for _, b in actions) != masks[name]:
        raise ValueError("unexpected edit sequence")
    results = []
    for event, (start, _) in enumerate(actions):
        data = [(folder / f"{name}-edit-{event}-{t:+04d}.png").read_bytes() for t in EDIT_TIMES]
        if not data[0] or not data[-1] or data[0] == data[-1] or data[-1] != data[-2]:
            raise ValueError("edit did not settle between distinct images")
        first = 1 + max(i for i, image in enumerate(data) if image != data[-1])
        before = rows[start-1]
        stop = actions[event+1][0] if event+1 < len(actions) else len(rows)
        for index in range(start, stop):
            if rows[index]["terrain_faces"] != before["terrain_faces"]:
                break
        else:
            raise ValueError("no change in terrain count after input")
        if rows[index]["pending"] or rows[index]["fallback"]:
            raise ValueError("incomplete edit when face count changed")
        results.append(dict(input_tick=rows[start]["tick"], swaps=index+1-start,
                            vblanks=sum(r["vblanks"] for r in rows[start:index+1]),
                            settled_capture_ms=EDIT_TIMES[first]))
    return results


def cutter_work(rows):
    """Infer publications from the fixed three-cutter replay, never from console averages.

    See cutter_trace_changes_only_the_same_three_keys_every_six_ticks.
    Each change replaces pending work for those exact three keys. The
    pending counter includes the partial job, even when the queue is empty.
    """
    camera = ("x_bits", "y_bits", "z_bits", "yaw_bits", "pitch_bits")
    view = unpack("<5I", pack("<5f", 4.5, 95., 15.5, 0., -0.55))
    previous = 2952
    outstanding = 0
    replaced = 0
    cycles = 0
    groups = {}
    if (not rows or rows[0]["tick"] != previous + 1 or not 240 <= rows[-1]["tick"] - previous <= 300
            or rows[0]["buttons"] != 8):
        raise ValueError("not the fixed cutter replay")
    released = False
    for row in rows:
        tick = row["tick"]
        if (not 0 <= tick - previous < 6 or not 0 <= row["pending"] <= 3 or
                (row["buttons"] and (row["buttons"] != 8 or tick > 2958 or released)) or
                any(row[k] for k in ("center_miss", "fallback", "rejected")) or
                (row["chunk_x"], row["chunk_z"]) != (1, 1) or
                tuple(row[k] for k in camera) != view):
            raise ValueError("unaccounted movement or terrain in cutter trace")
        released |= not row["buttons"]
        if tick // 6 != previous // 6:
            replaced += outstanding
            outstanding = 3
            cycles += 1
        count = outstanding - row["pending"]
        if count < 0:
            raise ValueError("pending work increased without a cutter tick")
        key = str(count) if count else ("partial" if outstanding else "idle")
        groups.setdefault(key, []).append(row)
        outstanding = row["pending"]
        previous = tick

    def costs(group):
        n = len(group)
        return dict(frames=n, missed_vblanks=sum(max(0, r["vblanks"]-1) for r in group),
                    peak_cpu_ge_us=max(r["cpu_us"] + r["ge_wait_us"] for r in group),
                    **{k: sum(r[k] for r in group) / n for k in
                       ("cpu_us", "ge_wait_us", "vblank_us", "horizon_us")})

    return dict(cycles=cycles, superseded=replaced, remaining=outstanding,
                inferred_publications=3*cycles-replaced-outstanding,
                by_count={k: costs(group) for k, group in groups.items()})


def compare_play(name, left, right, check_edits=False):
    x, a = read_play(left, name)
    y, b = read_play(right, name)

    def describe(rows, meta):
        return dict(summary(rows), renderer=meta["renderer"], sha256=meta["sha256"],
                    start_tick=rows[0]["tick"], end_tick=rows[-1]["tick"])

    result = dict(scene=name, segment=WINDOWS[name][0], before=describe(x, a),
                  after=describe(y, b), paired=paired_views(x, y))
    if name == "cutters":
        result["before"]["cutter_work"] = cutter_work(x)
        result["after"]["cutter_work"] = cutter_work(y)
    if check_edits:
        if name not in ("archive", "workshop"):
            raise ValueError("edit checks need archive or workshop")
        for label, folder, rows in [("before", left, x), ("after", right, y)]:
            result[label]["edits"] = edit_responses(name, folder, rows)
        for i in range(len(result["before"]["edits"])):
            for t in (EDIT_TIMES[0], EDIT_TIMES[-1]):
                screen = f"{name}-edit-{i}-{t:+04d}.png"
                if (left / screen).read_bytes() != (right / screen).read_bytes():
                    raise ValueError(f"edit endpoint changed: {screen}")
    return result


if __name__ == "__main__":
    import argparse
    from pathlib import Path

    cli = argparse.ArgumentParser(description="Compare active PPSSPP intervals between menu visits")
    cli.add_argument("scene", choices=WINDOWS)
    cli.add_argument("before", type=Path)
    cli.add_argument("after", type=Path)
    cli.add_argument("--check-edits", action="store_true",
                     help="compare the --edit-frames endpoints and the time of the first settled capture")
    args = cli.parse_args()
    print(json.dumps(compare_play(args.scene, args.before, args.after, args.check_edits), indent=2))
