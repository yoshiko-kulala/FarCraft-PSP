"""Compare visible RGB samples from two matched record.py --keep-source runs."""
import argparse
from pathlib import Path
from statistics import mean

SIZE = 512 * 272 * 4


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
    args = parser.parse_args()
    values = compare(args.before, args.after)
    counts, errors, peaks = zip(*values)
    print(f"frames={len(values)} changed_mean={mean(counts):.2f} changed_max={max(counts)} "
          f"mae={mean(errors):.4f} peak={max(peaks)} "
          f"changed_frames={sum(c != 0 for c in counts)} changed_total={sum(counts)}")
    if args.motion:
        for label, path in (("before", args.before), ("after", args.after)):
            total, repeats = static_steps(path)
            print(f"{label} equal_central_rgb={len(repeats)}/{total} last={repeats[-1:]}")
    if args.require_identical and any(counts):
        raise SystemExit(1)
