"""Compare visible RGB samples from two matched record.py --keep-source runs."""
import argparse
import json
from itertools import zip_longest
from pathlib import Path
from statistics import mean

SIZE = 512 * 272 * 4


def check_terrain(a, b):
    """Allow different renderers, but require matching capture conditions."""
    from record import terrain_metrics
    reference = None
    for folder in (a, b):
        info = json.loads((folder / "terrain.json").read_text())
        actual = terrain_metrics((folder / "run.log").read_text(errors="replace"), info["terrain"])
        if any(info.get(k) != v for k, v in actual.items()):
            raise ValueError("terrain summary differs from the recorded game")
        if (info["capture_hz"] not in (30, 60) or info["frames"] <= 0
                or (folder / "frames.rgba").stat().st_size != info["frames"] * SIZE):
            raise ValueError("incorrect recording length or rate")
        conditions = (info["route"], info["seed"], info["terrain"], info["clip"], info["frames"], info["capture_hz"])
        if reference is not None and reference != conditions:
            raise ValueError("different route, seed, terrain, clipping, duration or capture rate")
        reference = conditions


def check_coverage(a, b, *, require_same=False):
    """Allow a different budget but verify every reported chunk and center."""
    from record import coverage_metrics
    check_terrain(a, b)
    grids = []
    queues = []
    reference = None
    for folder in (a, b):
        info = json.loads((folder / "terrain.json").read_text())
        coverage = json.loads((folder / "coverage.json").read_text())
        raw_log = (folder / "run.log").read_text(errors="replace")
        actual = coverage_metrics(raw_log, info, info["budget_ms"])
        if coverage != actual:
            raise ValueError("coverage summary differs from the recorded game")
        centers = [s["center"] for s in actual["samples"]]
        if reference is not None and reference != centers:
            raise ValueError("different detail center trajectory")
        reference = centers
        queues.append([s["pending"] for s in actual["samples"]])
        # Each mask starts at center-radius. Identical centers and radii
        # make the bits comparable even when ring slots have wrapped.
        grids.append([tuple(int(v, 16) for v in line.split()[9:])
                      for line in raw_log.splitlines() if line.startswith("FC COVER ")])
    matched = []
    for frame, (left, right) in enumerate(zip(*grids, strict=True)):
        matched.append(left == right)
        if require_same:
            if left != right:
                raise ValueError(f"different detail grid at frame {frame}")
            if queues[0][frame] != queues[1][frame]:
                raise ValueError(f"different terrain queue length at frame {frame}")
    return matched


def wait_summary(coverage):
    """Durations are in recorded frames. Only resolved requests enter percentiles."""
    spans = coverage["intervals"]
    durations = sorted(s["frames"] for s in spans if s["reason"] == "resident")

    def percentile(p):
        return durations[(len(durations) * p - 1) // 100] if durations else None

    # Inspect the center at every frame. A distant request may become
    # urgent during flight without its world key ever changing.
    near = 0
    nearest = None
    for span in spans:
        x, z = span["chunk"]
        for frame in range(span["start"], span["end"]):
            cx, cz = coverage["samples"][frame]["center"]
            distance = max(abs(x - cx), abs(z - cz))
            near += distance <= 2
            if nearest is None or distance < nearest:
                nearest = distance
    return dict(resolved=len(durations), p50=percentile(50), p95=percentile(95),
                evicted=sum(s["reason"] == "evicted" for s in spans),
                unfinished=sum(s["reason"] == "end" for s in spans),
                longest_observed=coverage["longest_chunk_run"], nearest_ring=nearest,
                central_5x5_chunk_frames=near)


def compare(a, b):
    left, right = a / "frames.rgba", b / "frames.rgba"
    size = left.stat().st_size
    if not size or size % SIZE or size != right.stat().st_size:
        raise ValueError("different durations or incomplete recording")
    samples = []
    with left.open("rb") as ref, right.open("rb") as trial:
        for _ in range(size // SIZE):
            p = memoryview(ref.read(SIZE)).cast("I")
            q = memoryview(trial.read(SIZE)).cast("I")
            if p == q:
                samples.append((0, 0., 0))
                continue
            changed = error = peak = 0
            for i in range(0, len(p), 512):
                for j in range(i, i + 480):
                    x, y = p[j], q[j]
                    if (x ^ y) & 0xffffff:
                        changed += 1
                        for k in (0, 8, 16):
                            d = abs(((x >> k) & 255) - ((y >> k) & 255))
                            error += d
                            peak = max(peak, d)
            samples.append((changed, error / (480 * 272 * 3), peak))
    return samples


def transitions(folder):
    """Yield each visible RGB change, preserving its zero-based frame number."""
    previous = None
    with (folder / "frames.rgba").open("rb") as movie:
        step = 0
        while raw := movie.read(SIZE):
            if len(raw) != SIZE:
                raise ValueError("incomplete recording")
            area = b"".join(raw[y * 2048:y * 2048 + 1920] for y in range(272))
            rgb = tuple(area[i::4] for i in range(3))
            if rgb != previous:
                yield step, rgb
            previous = rgb
            step += 1
    if step == 0:
        raise ValueError("empty recording")


def match_transitions(before, after):
    """For fixed cameras only. Frame diffs and frame times remain separate."""
    shifts = []
    for a, b in zip_longest(transitions(before), transitions(after)):
        if a is None or b is None or a[1] != b[1]:
            raise ValueError(f"different RGB state at transition {len(shifts)}")
        shifts.append(b[0] - a[0])
    return shifts


def static_steps(folder):
    """Consecutive equal RGB regions in the centre of a fixed-tick movie."""
    previous = None
    repeats = []
    with (folder / "frames.rgba").open("rb") as movie:
        step = 0
        while raw := movie.read(SIZE):
            if len(raw) != SIZE:
                raise ValueError("incomplete recording")
            area = b"".join(raw[(y * 512 + 96) * 4:(y * 512 + 384) * 4] for y in range(56, 220))
            rgb = tuple(area[i::4] for i in range(3))
            if rgb == previous:
                repeats.append(step)
            previous = rgb
            step += 1
    if step < 2:
        raise ValueError("motion requires two or more frames")
    return step - 1, repeats


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("--motion", action="store_true",
                        help="also count consecutive equal central RGB regions in each recording")
    parser.add_argument("--require-identical", action="store_true",
                        help="fail when any visible RGB sample differs before compression")
    parser.add_argument("--transitions", action="store_true",
                        help="check the order of all distinct views of a stationary scene")
    parser.add_argument("--check-terrain", action="store_true",
                        help="verify the terrain logs and match route, seed, clipping and duration")
    parser.add_argument("--check-coverage", action="store_true",
                        help="also verify both coverage traces and match the detail center trajectory")
    parser.add_argument("--require-same-coverage", action="store_true",
                        help="require identical detail grids and terrain queue lengths on every frame")
    args = parser.parse_args()
    if args.check_coverage or args.require_same_coverage:
        same_grid = check_coverage(args.before, args.after, require_same=args.require_same_coverage)
        for name, path in (("before", args.before), ("after", args.after)):
            summary = wait_summary(json.loads((path / "coverage.json").read_text()))
            print(name, " ".join(f"{key}={value}" for key, value in summary.items()))
    elif args.check_terrain:
        check_terrain(args.before, args.after)
    values = compare(args.before, args.after)
    counts, errors, peaks = zip(*values)
    print(f"frames={len(values)} changed_mean={mean(counts):.2f} changed_max={max(counts)} "
          f"mae={mean(errors):.4f} peak={max(peaks)} "
          f"changed_frames={sum(c != 0 for c in counts)} changed_total={sum(counts)}")
    if args.check_coverage or args.require_same_coverage:
        changed = sum(same and count != 0 for same, count in zip(same_grid, counts, strict=True))
        print(f"same_detail_grid={sum(same_grid)} changed_on_same_grid={changed}")
    if args.motion:
        for label, path in (("before", args.before), ("after", args.after)):
            total, repeats = static_steps(path)
            print(f"{label} equal_central_rgb={len(repeats)}/{total} last={repeats[-1:]}")
    if args.transitions:
        shifts = match_transitions(args.before, args.after)
        print(f"states={len(shifts)} earliest_shift={min(shifts)} latest_shift={max(shifts)}")
    if args.require_identical and any(counts):
        raise SystemExit(1)
