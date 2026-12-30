"""Replay real mining checkpoints in isolated PPSSPP instances and compare wall detail."""
import hashlib
import os
from pathlib import Path
import secrets
import subprocess
from tempfile import TemporaryDirectory

from run_benchmark import LOCAL, ROOT, verify

PROBE = ROOT / "engine/target/release/examples/first_tools"
CONTROLS = ("2.8:8:0.1,3.1:64:0.1,3.4:64:0.1,3.7:64:0.1,4:64:0.1,"
            "4.3:32:0.1,4.6:16384:0.1,4.9:16384:0.1,8.4:8:0.1,"
            "9.1:8192:0.25,9.55:32768:0.25,10.6:8:0.1,11:16:0.1,11.3:16384:0.1")


def capture(mode, out, source):
    out.mkdir()
    folder = ROOT / f"build/{mode}-ppsspp"
    verify(folder, "farcraft-psp.prx")
    with TemporaryDirectory(dir=LOCAL) as tmp:
        mem = Path(tmp)
        saves = mem / "PSP/FARCRAFT_DEV"
        saves.mkdir(parents=True)
        initial = saves / "C.FCS"
        initial.write_bytes(source)
        pbp = mem / "EBOOT.PBP"
        pbp.write_bytes((folder / "EBOOT.PBP").read_bytes())
        print(mode, hashlib.sha256(pbp.read_bytes()).hexdigest(), flush=True)
        times = ",".join(f"{8.68+i/30:.4f}:{out}/{i:03d}.png" for i in range(48))
        with (out / "run.log").open("wb") as log:
            subprocess.run([LOCAL / "squashfs-root/bin/PPSSPPHeadless", "--graphics=software",
                            f"--memstick={mem}", "--timeout-emulated=14", f"--press={CONTROLS}",
                            f"--screenshot-at={times}", pbp], check=True, timeout=180,
                           cwd=mem, env=dict(os.environ, HOME=tmp), stdout=log,
                           stderr=subprocess.STDOUT)
        if b"FC EXIT" not in (out / "run.log").read_bytes() or initial.read_bytes() != source:
            raise RuntimeError("unclean exit or changed source island")


def score(folder):
    # Left wall, above the survival bars and below the equipment panel.
    # Count single-pixel red reversals. A seam or normal texture boundary
    # can also register, so check a large reduction, not a zero count.
    raw = subprocess.check_output([
        "ffmpeg", "-v", "error", "-i", folder / "%03d.png", "-vf", "crop=165:135:0:46",
        "-pix_fmt", "rgb24", "-f", "rawvideo", "-"
    ], timeout=45)
    size = 165 * 135 * 3
    if len(raw) != size * 48:
        raise ValueError("expected 48 shaft views")
    frames = [raw[i:i+size:3] for i in range(0, len(raw), size)]
    if len(set(frames[:12])) != 1 or len(set(frames)) < 5:
        raise ValueError("missing stationary view or turn")
    if max(map(max, frames)) > 140:
        raise ValueError("unexpected bright pixels inside the shaft")
    counts = []
    for frame in frames:
        n = 0
        for start in range(0, len(frame), 165):
            row = frame[start:start+165]
            n += sum(a == c and abs(a-b) >= 4 for a, b, c in zip(row, row[1:], row[2:]))
        counts.append(n)
    print(folder.name, "initial", counts[0], "maximum", max(counts), "sum", sum(counts))
    return counts


def sky_samples(folder):
    # This camera is below solid ground. Scan the wall/ceiling seam as well
    # as the wall. The inventory, hotbar and health bars lie outside the band.
    raw = subprocess.check_output([
        "ffmpeg", "-v", "error", "-i", folder / "%03d.png", "-vf", "crop=480:150:0:32",
        "-pix_fmt", "rgb24", "-f", "rawvideo", "-"
    ], timeout=45)
    if len(raw) != 480 * 150 * 3 * 48:
        raise ValueError("missing ceiling samples")
    return sum(b > 126 and b > r + 40 for r, b in zip(raw[0::3], raw[2::3]))


def compare(left, right, movie):
    before, after = score(left), score(right)
    gaps = sky_samples(left), sky_samples(right)
    print(right.name, "sky-coloured pixels before and after", gaps, flush=True)
    if not gaps[0] or gaps[1]:
        raise ValueError("unexpected control or a gap at the ceiling")
    if before[0] < 100 or after[0] > 10 or sum(after) * 10 > sum(before):
        raise ValueError("unexpected control or persistent stripes")
    subprocess.run(["ffmpeg", "-v", "error", "-n", "-framerate", "30", "-i", left / "%03d.png",
                    "-framerate", "30", "-i", right / "%03d.png", "-filter_complex",
                    "[0:v]crop=480:272:0:0[a];[1:v]crop=480:272:0:0[b];[a][b]hstack",
                    "-an", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "15",
                    "-movflags", "+faststart", movie], check=True, timeout=60)


def main():
    os.umask(0o077)
    root = ROOT / "results/videos" / f"mine-{secrets.token_hex(4)}"
    root.mkdir(parents=True)
    print(root, flush=True)
    for place in ("tunnel", "alloy"):
        path = root / f"{place}.FCS"
        subprocess.run([PROBE, "--" + place, path], check=True)
        source = path.read_bytes()
        left, right = root / f"{place}-paired", root / f"{place}-single"
        capture("clip-paired", left, source)
        capture("demo", right, source)
        compare(left, right, root / f"{place}.mp4")


if __name__ == "__main__":
    main()
