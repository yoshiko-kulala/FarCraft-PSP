"""Compare PPSSPP play builds through the same submerged turn and camp respawn."""
import argparse
import hashlib
import os
from pathlib import Path
import secrets
import subprocess
from tempfile import TemporaryDirectory

from run_benchmark import LOCAL, ROOT, verify


def capture(folder, output, source, flags, *, swim=False):
    output.mkdir()
    verify(folder, "farcraft-psp.prx")
    with TemporaryDirectory(dir=LOCAL) as tmp:
        mem = Path(tmp)
        saves = mem / "PSP/FARCRAFT_DEV"
        saves.mkdir(parents=True)
        (saves / "C.FCS").write_bytes(source)
        pbp = mem / "EBOOT.PBP"
        pbp.write_bytes((folder / "EBOOT.PBP").read_bytes())
        print(folder.name, hashlib.sha256(pbp.read_bytes()).hexdigest(), flush=True)
        # Resume in a two-block column. Rotate while air runs down. After
        # respawning, manually save a second generation and exit the island.
        keys = ("2.8:8:0.1,3.1:64:0.1,3.4:64:0.1,3.7:64:0.1,4:64:0.1,"
                "4.3:32:0.1,4.6:16384:0.1,4.9:16384:0.1,8.4:8:0.1,"
                "9.4:8192:2.6,12.4:16384:0.38,13.4:4096:0.38,"
                "19.4:8:0.1,19.7:64:0.1,20:64:0.1,20.3:64:0.1,20.6:16384:0.1,"
                "21.2:8:0.1,21.5:8:0.1,21.8:16:0.1,22.1:16384:0.1")
        if swim:
            keys = (keys.split("9.4:", 1)[0] +
                    "9.4:768:3.8,13:8:0.1,13.3:64:0.1,13.6:64:0.1,13.9:64:0.1,"
                    "14.2:16384:0.1,14.8:8:0.1,15.1:8:0.1,15.4:16:0.1,15.7:16384:0.1")
        rate = 20 if swim else 10
        times = ",".join(f"{8.7+i/rate:.2f}:{output}/{i:03d}.png" for i in range(80))
        with (output / "run.log").open("wb") as log:
            subprocess.run([LOCAL / "squashfs-root/bin/PPSSPPHeadless", "--graphics=software",
                            f"--memstick={mem}", "--timeout-emulated=24", f"--press={keys}",
                            f"--screenshot-at={times}", pbp], check=True, timeout=200,
                           cwd=mem, env=dict(os.environ, HOME=str(mem)), stdout=log,
                           stderr=subprocess.STDOUT)
        if b"FC EXIT" not in (output / "run.log").read_bytes():
            raise RuntimeError("unclean game exit")
        result = (saves / "D.FCS").read_bytes()
        if (saves / "C.FCS").read_bytes() != source:
            raise RuntimeError("the original pool changed")
        probe = ROOT / "engine/target/release/examples" / ("swim" if swim else "team")
        subprocess.run([probe, *flags,
                        saves / "C.FCS", saves / "D.FCS"], check=True)
    return result


def stone_counts(folder, *, underwater=False):
    # Inspect the wall just above the crosshair. There are no UI elements
    # in this rectangle and no view of the open top at the initial pitch.
    raw = subprocess.check_output([
        "ffmpeg", "-v", "error", "-i", folder / "%03d.png", "-frames:v", "6",
        "-vf", "crop=96:36:192:88", "-pix_fmt", "rgb24", "-f", "rawvideo", "-"
    ], timeout=30)
    size = 96 * 36 * 3
    if len(raw) != size * 6:
        raise RuntimeError("missing wall samples")

    def stone(r, g, b):
        if underwater:
            return 60 < r < 110 and 22 < g - r < 40 and 15 < b - g < 28
        return 25 < g < 190 and g <= r <= b and b - g <= 16

    return [sum(1 for rgb in zip(frame[::3], frame[1::3], frame[2::3]) if stone(*rgb))
            for frame in (raw[i:i+size] for i in range(0, len(raw), size))]


def surface_pixels(path):
    # On the first dry frame this rectangle is entirely below the waterline,
    # between the survival bars and the placement notice. A clipped top used
    # to reveal distant trees and then, with walls restored, a stone triangle.
    raw = subprocess.check_output([
        "ffmpeg", "-v", "error", "-i", path, "-vf", "crop=90:24:225:184",
        "-pix_fmt", "rgb24", "-f", "rawvideo", "-"
    ], timeout=30)
    if len(raw) != 90 * 24 * 3:
        raise RuntimeError("missing waterline sample")
    return sum(1 for r, g, b in zip(raw[::3], raw[1::3], raw[2::3])
               if 50 < r < 120 and 50 < g - r < 105 and 20 < b - g < 48)


def horizon_views(folder):
    # No input except both shoulders. Test the horizon after reaching
    # the top. Neither the edited blocks nor the camera should change.
    raw = subprocess.check_output([
        "ffmpeg", "-v", "error", "-start_number", "46", "-i", folder / "%03d.png",
        "-frames:v", "34", "-vf", "crop=400:70:40:100",
        "-pix_fmt", "rgb24", "-f", "rawvideo", "-"
    ], timeout=30)
    size = 400 * 70 * 3
    if len(raw) != size * 34:
        raise RuntimeError("missing frames after surfacing")
    return len(set(raw[i:i+size] for i in range(0, len(raw), size)))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--wall", action="store_true", help="Place the eye 29 cm from the wall")
    parser.add_argument("--tint", action="store_true", help="Compare walls with and without tint")
    parser.add_argument("--swim", action="store_true", help="Surface in build mode with and without tint")
    args = parser.parse_args()
    if args.swim and (args.wall or args.tint):
        parser.error("--swim uses its own pool and includes the tint comparison")
    tinted = args.tint or args.swim
    flags = ["--rescue"] + (["--wall"] if args.wall else [])
    probe = "swim" if args.swim else "team"
    if args.swim:
        flags = []
    os.umask(0o077)
    root = ROOT / "results/videos" / f"pool-{secrets.token_hex(4)}"
    root.mkdir(parents=True)
    print(root, flush=True)
    with TemporaryDirectory(dir=LOCAL) as tmp:
        path = Path(tmp) / "C.FCS"
        subprocess.run([ROOT / "engine/target/release/examples" / probe, *flags, path], check=True)
        source = path.read_bytes()
    before, after = root / "before", root / "after"
    left = "pool-walls-ppsspp" if tinted else "pool-off-ppsspp"
    right = "demo-ppsspp" if tinted else "pool-walls-ppsspp"
    old = capture(ROOT / "build" / left, before, source, flags, swim=args.swim)
    new = capture(ROOT / "build" / right, after, source, flags, swim=args.swim)
    if old != new:
        raise RuntimeError("save bytes differ")
    if not args.swim:
        counts = stone_counts(before), stone_counts(after, underwater=tinted)
        print("Wall pixels", counts, flush=True)
        if counts != ([96 * 36 if tinted else 0] * 6, [96 * 36] * 6):
            raise RuntimeError("the front wall is missing or the reference view changed")

    def frames(folder):
        values = [(folder / f"{i:03d}.png").read_bytes() for i in range(80)]
        if any(v[:4] != b"\x89PNG" for v in values) or len(set(values[:55])) < 10:
            raise RuntimeError("missing images or no turn")
        return values

    a, b = frames(before), frames(after)
    different = [i for i in range(80) if a[i] != b[i]]
    print("Different frames", different, flush=True)
    low, high = (26, 36) if args.swim else (50, 70)
    if not low <= len(different) <= high or different != list(range(len(different))):
        raise RuntimeError("missing underwater frames or mismatching camera after leaving water")
    if args.swim:
        sample = after / f"{len(different):03d}.png"
        pixels = surface_pixels(sample)
        print("First dry frame", sample.name, "water pixels", pixels)
        if pixels != 90 * 24:
            raise RuntimeError("hole in the top face while surfacing")
        if horizon_views(after) != 1:
            raise RuntimeError("the camera still bobs after surfacing")
    rate = "20" if args.swim else "10"
    subprocess.run(["ffmpeg", "-v", "error", "-n", "-framerate", rate, "-i", before / "%03d.png",
                    "-framerate", rate, "-i", after / "%03d.png", "-filter_complex",
                    "[0:v]crop=480:272:0:0[left];[1:v]crop=480:272:0:0[right];[left][right]hstack",
                    "-an", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "16", "-movflags",
                    "+faststart", root / "pool.mp4"], check=True)
    print(f"Matched saves and dry views, 80 frame pairs at {rate} Hz")


if __name__ == "__main__":
    main()
