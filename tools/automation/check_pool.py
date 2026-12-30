"""Compare PPSSPP play builds through the same submerged turn and camp respawn."""
import argparse
import hashlib
import os
from pathlib import Path
import secrets
import subprocess
from tempfile import TemporaryDirectory

from run_benchmark import LOCAL, ROOT, verify


def capture(folder, output, source, flags):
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
        times = ",".join(f"{8.7+i/10:.2f}:{output}/{i:03d}.png" for i in range(80))
        with (output / "run.log").open("wb") as log:
            subprocess.run([LOCAL / "squashfs-root/bin/PPSSPPHeadless", "--graphics=software",
                            f"--memstick={mem}", "--timeout-emulated=24", f"--press={keys}",
                            f"--screenshot-at={times}", pbp], check=True, timeout=200,
                           cwd=mem, env=dict(os.environ, HOME=str(mem)), stdout=log,
                           stderr=subprocess.STDOUT)
        if b"FC EXIT" not in (output / "run.log").read_bytes():
            raise RuntimeError("unclean game exit")
        result = (saves / "D.FCS").read_bytes()
        subprocess.run([ROOT / "engine/target/release/examples/team", *flags,
                        saves / "C.FCS", saves / "D.FCS"], check=True)
    return result


def stone_counts(folder):
    # Inspect the wall just above the crosshair. There are no UI elements
    # in this rectangle and no view of the open top at the initial pitch.
    raw = subprocess.check_output([
        "ffmpeg", "-v", "error", "-i", folder / "%03d.png", "-frames:v", "6",
        "-vf", "crop=96:36:192:88", "-pix_fmt", "rgb24", "-f", "rawvideo", "-"
    ], timeout=30)
    size = 96 * 36 * 3
    if len(raw) != size * 6:
        raise RuntimeError("missing wall samples")
    return [sum(1 for r, g, b in zip(frame[::3], frame[1::3], frame[2::3])
                if 25 < g < 190 and g <= r <= b and b - g <= 16)
            for frame in (raw[i:i+size] for i in range(0, len(raw), size))]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--wall", action="store_true", help="Place the eye 29 cm from the wall")
    args = parser.parse_args()
    flags = ["--rescue"] + (["--wall"] if args.wall else [])
    os.umask(0o077)
    root = ROOT / "results/videos" / f"pool-{secrets.token_hex(4)}"
    root.mkdir(parents=True)
    print(root, flush=True)
    with TemporaryDirectory(dir=LOCAL) as tmp:
        path = Path(tmp) / "C.FCS"
        subprocess.run([ROOT / "engine/target/release/examples/team", *flags, path], check=True)
        source = path.read_bytes()
    before, after = root / "before", root / "after"
    old = capture(ROOT / "build/pool-off-ppsspp", before, source, flags)
    new = capture(ROOT / "build/demo-ppsspp", after, source, flags)
    if old != new:
        raise RuntimeError("save bytes differ")
    if any(stone_counts(before)) or min(stone_counts(after)) != 96 * 36:
        raise RuntimeError("the front wall is missing or the reference view changed")

    def frames(folder):
        values = [(folder / f"{i:03d}.png").read_bytes() for i in range(80)]
        if any(v[:4] != b"\x89PNG" for v in values) or len(set(values[:55])) < 10:
            raise RuntimeError("missing images or no turn")
        return values

    a, b = frames(before), frames(after)
    different = [i for i in range(80) if a[i] != b[i]]
    print("Different frames", different, flush=True)
    if different[:50] != list(range(50)) or different[-1] >= 70:
        raise RuntimeError("missing walls or mismatching camera after respawn")
    subprocess.run(["ffmpeg", "-v", "error", "-n", "-framerate", "10", "-i", before / "%03d.png",
                    "-framerate", "10", "-i", after / "%03d.png", "-filter_complex",
                    "[0:v]crop=480:272:0:0[left];[1:v]crop=480:272:0:0[right];[left][right]hstack",
                    "-an", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "16", "-movflags",
                    "+faststart", root / "pool.mp4"], check=True)
    print("Matched saves and post-respawn views, 80 frame pairs at 10 Hz")


if __name__ == "__main__":
    main()
