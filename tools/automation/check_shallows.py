"""Compare water in three isolated, instrumented PPSSPP play builds."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import secrets
import subprocess
from tempfile import TemporaryDirectory

from play_timing import parse_play, summary
from run_benchmark import LOCAL, ROOT, verify

PROBE = ROOT / "engine/target/release/examples/shallows"
KEYS = ("2.8:8:0.1,3.1:64:0.1,3.4:64:0.1,3.7:64:0.1,4:64:0.1,"
        "4.3:32:0.1,4.6:16384:0.1,4.9:16384:0.1,8.4:8:0.1,"
        "9.4:8192:0.4,10.6:32768:0.4,13:8:0.1,13.3:64:0.1,13.6:64:0.1,13.9:64:0.1,"
        "14.2:16384:0.1,14.8:8:0.1,15.1:8:0.1,15.4:16:0.1,15.7:16384:0.1")


def turn_inputs(rows):
    # Each advance samples one pad for all fixed ticks since the last frame.
    # The first interval is omitted by the clock trace while the camera rests.
    keys = bytearray()
    for row in rows:
        n = row["tick"] - len(keys)
        key = {0: 0, 8: 0, 8192: 1, 32768: 2}.get(row["buttons"])
        if not 0 <= n <= 6 or key is None:
            raise ValueError("unexpected pad or missed tick")
        keys.extend([key] * n)
    if not 260 <= len(keys) <= 290:
        raise ValueError("unexpected simulation duration")
    for button, start in ((1, 60), (2, 132)):
        n = keys.count(button)
        if not 21 <= n <= 27 or abs(keys.index(button) - start) > 4 or bytes([button])*n not in keys:
            raise ValueError("unexpected turn timing")
    return keys


def capture(root, place, radius):
    name = f"shallows-{radius}" if radius else "stable"
    folder = ROOT / f"build/timing-ppsspp-{name}"
    wade = place == "wade"
    if wade:
        folder = folder.with_name(folder.name + "-wade")
    out = root / f"{place}-{radius}"
    out.mkdir()
    verify(folder, "farcraft-psp.prx")
    with TemporaryDirectory(dir=LOCAL) as tmp:
        mem = Path(tmp)
        saves = mem / "PSP/FARCRAFT_PREVIEW"
        saves.mkdir(parents=True)
        initial, result = saves / "C.FCS", saves / "D.FCS"
        subprocess.run([PROBE, place, initial], check=True)
        source = initial.read_bytes()
        pbp = mem / "EBOOT.PBP"
        pbp.write_bytes((folder / "EBOOT.PBP").read_bytes())
        print(place, name, hashlib.sha256(pbp.read_bytes()).hexdigest(), flush=True)
        controls = KEYS.replace("9.4:8192:0.4,10.6:32768:0.4,", "") if wade else KEYS
        captures = [(8.7+i/20, f"{i:03d}") for i in range(80)]
        if wade:
            # Drag delays eye immersion until tick 103. Interleave samples
            # during the dive without moving the 20 Hz video or HUD timing.
            captures += [(8.725+i/20, f"bed-{i-30:03d}") for i in range(30, 40)]
        times = ",".join(f"{t:.3f}:{out}/{name}.png" for t, name in sorted(captures))
        with (out / "run.log").open("wb") as log:
            subprocess.run([LOCAL / "squashfs-root/bin/PPSSPPHeadless", "--graphics=software",
                            f"--memstick={mem}", "--timeout-emulated=20", f"--press={controls}",
                            f"--screenshot-at={times}", pbp], check=True, timeout=200,
                           cwd=mem, env=dict(os.environ, HOME=str(mem)), stdout=log,
                           stderr=subprocess.STDOUT)
        log = (out / "run.log").read_text(errors="replace")
        if log.splitlines().count("FC WADE") != int(wade):
            raise ValueError("wrong analog playback build")
        if "FC EXIT" not in log or initial.read_bytes() != source:
            raise RuntimeError("unclean game exit or changed source save")
        marker = [line.split()[2:] for line in log.splitlines() if line.startswith("FC SHALLOWS ")]
        allocated = 0
        if radius:
            if len(marker) != 1 or len(marker[0]) != 3:
                raise ValueError("missing surface report")
            measured, allocated, overflow = map(int, marker[0])
            if measured != radius or not allocated or overflow:
                raise ValueError("wrong distance, no water, or incomplete geometry")
        elif marker:
            raise ValueError("reference must be opaque")
        rows = parse_play(log, "stable")
        rows = [row for row in rows if row["segment"] == 2]
        stats = summary(rows)
        keys = bytearray() if wade else turn_inputs(rows)
        inputs = mem / "turns.bin"
        inputs.write_bytes(keys)
        print(stats, keys.count(1), keys.count(2), flush=True)
        subprocess.run([PROBE, place, initial, result, inputs], check=True)
        stats.update(water_bytes=allocated, radius=radius, place=place,
                     sha256=hashlib.sha256(pbp.read_bytes()).hexdigest())
        (out / "metrics.json").write_text(json.dumps(stats, indent=2) + "\n")
        # Matching input ticks alone would not establish an identical camera.
        poses = [(r["tick"], r["chunk_x"], r["chunk_z"], r["x_bits"], r["y_bits"],
                  r["z_bits"], r["yaw_bits"], r["pitch_bits"]) for r in rows]
        if wade:
            expected = [tuple(map(int, line.split())) for line in inputs.read_text().splitlines()]
            if not poses or poses[-1][0] != len(expected) or any(
                    not 1 <= t[0] <= len(expected) or t != expected[t[0]-1] for t in poses):
                raise ValueError("camera differs from PC at the same tick")
            print("matched", len(poses), "walking camera samples", flush=True)
        return source, result.read_bytes(), keys, poses


def check_seabed(folder):
    # Below the waterline this rectangle must show the submerged sand.
    # A missing contact used to expose very dark rock and bright sky.
    raw = subprocess.check_output([
        "ffmpeg", "-v", "error", "-i", folder / "%03d.png",
        "-vf", r"select=between(n\,30\,40),crop=160:16:160:72",
        "-fps_mode", "passthrough", "-pix_fmt", "rgb24", "-f", "rawvideo", "-"
    ], timeout=30)
    extra = subprocess.check_output([
        "ffmpeg", "-v", "error", "-i", folder / "bed-%03d.png",
        "-vf", "crop=160:16:160:72", "-pix_fmt", "rgb24", "-f", "rawvideo", "-"
    ], timeout=30)
    size = 160 * 16 * 3
    if len(raw) != size * 11 or len(extra) != size * 10:
        raise ValueError("missing underwater samples")

    def sand(frame):
        return sum(1 for r, g, b in zip(frame[::3], frame[1::3], frame[2::3])
                   if r > 48 and 80 < g < 200 and b < 220 and b - g < 65)

    raw += extra
    low = min(sand(raw[i:i+size]) for i in range(0, len(raw), size))
    print(folder.name, "minimum submerged sand pixels", low, flush=True)
    if low < 2500:
        raise ValueError("missing seabed")


def check_hint_changes(frames):
    # The route starts dry, swims for about three seconds, then returns.
    if len(frames) != 80 or len(set(frames)) != 2 or frames[0] != frames[-1]:
        raise ValueError("missing swimming or walking hint")
    changes = [i for i in range(1, len(frames)) if frames[i] != frames[i-1]]
    if len(changes) != 2 or not (5 <= changes[0] <= 9 and 67 <= changes[1] <= 72):
        raise ValueError("unexpected waterline hint timing")
    return changes


def check_wade_hints(folder):
    raw = subprocess.check_output([
        "ffmpeg", "-v", "error", "-i", folder / "%03d.png",
        "-vf", "crop=394:20:12:240", "-pix_fmt", "rgb24", "-f", "rawvideo", "-"
    ], timeout=30)
    size = 394 * 20 * 3
    if len(raw) != size * 80:
        raise ValueError("missing waterline hint samples")
    shifts = check_hint_changes([raw[i:i+size] for i in range(0, len(raw), size)])
    print(folder.name, "waterline hint switches", shifts, flush=True)


def compare(root, place):
    inputs = []
    samples = []
    for radius in (0, 4, 8):
        folder = root / f"{place}-{radius}"
        frames = [(folder / f"{i:03d}.png").read_bytes() for i in range(80)]
        if len(set(frames)) < 8 or not all(data.startswith(b"\x89PNG") for data in frames):
            raise ValueError("missing turn or image")
        if place == "wade":
            check_seabed(folder)
            check_wade_hints(folder)
        inputs += ["-framerate", "20", "-i", folder / "%03d.png"]
        raw = subprocess.check_output(["ffmpeg", "-v", "error", "-i", folder / "018.png",
                                       "-vf", "crop=480:272:0:0", "-pix_fmt", "rgb24",
                                       "-f", "rawvideo", "-"], timeout=20)
        if len(raw) != 480 * 272 * 3:
            raise ValueError("invalid sample")
        samples.append(raw)
    if place != "wade":
        check_surface(samples, place)
    subprocess.run(["ffmpeg", "-v", "error", "-n", *inputs, "-filter_complex",
                    "[0:v]crop=480:272:0:0[a];[1:v]crop=480:272:0:0[b];"
                    "[2:v]crop=480:272:0:0[c];[a][b][c]hstack=inputs=3",
                    "-an", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "16",
                    "-movflags", "+faststart", root / f"{place}.mp4"], check=True, timeout=60)


def check_surface(samples, place):
    if any(s[y*1440:y*1440+360] != samples[0][y*1440:y*1440+360]
           for y in range(36) for s in samples):
        raise ValueError("the dry control strip changed")

    def difference(a, b):
        # In the middle of the turn there is only water in this rectangle.
        return sum(abs(a[i]-b[i]) > 18 for y in range(120, 227)
                   for i in range((y*480+160)*3, (y*480+320)*3, 3))

    delta = [difference(samples[i], samples[j]) for i, j in [(0, 1), (0, 2), (1, 2)]]
    if min(delta) < 1000 or delta[1] <= delta[0]:
        raise ValueError(f"missing near or extended bed in {place} {delta}")
    print(place, "changed red samples", delta, flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--wade", action="store_true", help="Replay the analog stick at fixed ticks")
    args = parser.parse_args()
    os.umask(0o077)
    root = ROOT / "results/videos" / f"shallows-{secrets.token_hex(4)}"
    root.mkdir(parents=True)
    print(root, flush=True)
    for place in (("wade",) if args.wade else ("coast", "tank")):
        ref = capture(root, place, 0)
        for radius in (4, 8):
            other = capture(root, place, radius)
            if (args.wade and other[0] != ref[0]) or (not args.wade and other != ref):
                raise ValueError("save, input or camera path differs from the reference")
        compare(root, place)


if __name__ == "__main__":
    main()
