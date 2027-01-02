"""Replay the normal first_bucket or first_gear save in an isolated PPSSPP controller build."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import secrets
import subprocess
from tempfile import TemporaryDirectory

from play_timing import parse_play, save_play, summary
from run_benchmark import LOCAL, ROOT, verify

LOAD = ("2.8:8:0.1,3.1:64:0.1,3.4:64:0.1,3.7:64:0.1,4:64:0.1,"
        "4.3:16384:0.1,4.6:16384:0.1,8.4:8:0.1")


def check_stage(log, radius, refill=False, pail=None):
    lines = log.splitlines()
    if lines.count("FC SHORE") != 1 or "FC EXIT" not in lines:
        raise ValueError("missing shore controller or clean exit")
    if lines.count("FC SEA REFILL") != int(refill) or (refill and radius != 4):
        raise ValueError("unexpected sea refill mode")
    if (lines.count("FC SEA PAIL") != int(bool(pail)) or (pail and not refill)
            or lines.count("FC WATER PAIL") != int(pail == "all")):
        raise ValueError("unexpected sea collection rule")
    if any(key in lines for key in ("FC WADE", "FC RENEW", "FC RIPPLES", "FC GRADE", "FC FALLS")):
        raise ValueError("unexpected controller or surface variant")
    pool = [line.split()[2:] for line in lines if line.startswith("FC SHALLOWS ")]
    if radius:
        if len(pool) != 1 or len(pool[0]) != 3:
            raise ValueError("missing surface statistics")
        setting, size, overflow = map(int, pool[0])
        if setting != radius or size <= 0 or overflow:
            raise ValueError("incomplete surface")
        return size
    if pool:
        raise ValueError("expected the original water")
    return 0


def check_coverage(rows, returning):
    """At the one eastward boundary only, LOD covers the new outer strip."""
    seen = []
    edges = []
    for i, row in enumerate(rows):
        pos = row["chunk_x"], row["chunk_z"]
        if not seen or seen[-1] != pos:
            seen.append(pos)
            edges.append(i)
        if row["center_miss"] or row["rejected"]:
            raise ValueError("missing center or rejected mesh")
    if seen != ([(1, 0)] if returning else [(0, 0), (1, 0)]):
        raise ValueError(f"unexpected player route {seen}")
    last = 14
    for i, row in enumerate(rows):
        count = row["fallback"]
        if not returning and i >= edges[-1]:
            if count and count >= last:
                raise ValueError("outer strip not draining")
            last = count
        elif count:
            raise ValueError("unexpected LOD away from the boundary")
    if rows[-1]["fallback"] or rows[-1]["pending"]:
        raise ValueError("terrain still pending at the save")
    return sum(row["fallback"] > 0 for row in rows)


def check_dig(rows):
    # Tick counters describe the end of a swap. The same input covers
    # every step since the previous sample, even when two ticks elapsed.
    presses = [r for r in rows if r["buttons"] == 512]
    if not presses:
        raise ValueError("missing bucket input")
    start = presses[0]["tick"] - 303
    held = [tick - start for a, b in zip(rows, rows[1:]) if b["buttons"] == 256
            for tick in range(a["tick"], b["tick"])]
    if held != list(range(341, 368)):
        raise ValueError(f"unexpected mining steps {held}")


def record_leg(mem, dest, name, digest, seconds, *, frequency=20, dig=False):
    # SELECT is never injected. Resume, save and leave through the real menus.
    keys = [LOAD]
    if dig:
        keys.append("14.1:256:0.45")
    for i, mask in enumerate((8, 64, 64, 64, 16384, 8, 8, 16, 16384)):
        keys.append(f"{8.4+seconds+i*0.4:.2f}:{mask}:0.1")
    frames = int(seconds*frequency)
    shots = [f"{8.42+i/frequency:.2f}:{dest}/{name}-{i:03}.png" for i in range(frames)]
    shots.append(f"{8.4+seconds+1.92:.2f}:{dest}/{name}-saved.png")
    with (dest / f"{name}.log").open("wb") as log:
        subprocess.run([LOCAL / "squashfs-root/bin/PPSSPPHeadless", "--graphics=software",
                        f"--memstick={mem}", f"--timeout-emulated={max(21, int(seconds)+15)}", "--press="+",".join(keys),
                        "--screenshot-at="+",".join(shots), mem / "EBOOT.PBP"],
                       cwd=mem, env=dict(os.environ, HOME=str(mem)), timeout=240,
                       stdout=log, stderr=subprocess.STDOUT, check=True)
    trace = (dest / f"{name}.log").read_bytes()
    text = trace.decode()
    if (mem / "PSP/FARCRAFT_DEV").exists() or any(
            not (dest / f"{name}-{i:03}.png").is_file() for i in range(frames)):
        raise RuntimeError("unexpected storage or missing captures")
    save_play(dest, name, trace, "stable", digest)
    rows = parse_play(text, "stable")
    if {r["segment"] for r in rows} != {1, 2, 3}:
        raise ValueError("unexpected menu transitions")
    motion = [r for r in rows if r["segment"] == 2]
    totals = summary(motion)
    if abs(totals["elapsed_us"]/1e6-seconds) > 0.25:
        raise ValueError("interrupted playback")
    return text, motion, totals


def leg(mem, dest, returning, radius, digest, refill, dig, pail):
    name = "pour" if returning else "fill"
    text, motion, totals = record_leg(mem, dest, name, digest, 4 if returning else 6.5,
                                     dig=dig and not returning)
    size = check_stage(text, radius, refill, pail)
    if dig and not returning:
        check_dig(motion)
    totals["covered_frames"] = check_coverage(motion, returning)
    totals.update(surface_bytes=size, radius=radius, sha256=digest, refill=refill, dig=dig, pail=pail)
    (dest / f"{name}-active.json").write_text(json.dumps(totals, indent=2)+"\n")
    print(name, totals["frames"], "exchanges", round(totals["fps"], 2), "fps", size, "B", flush=True)


def check_water_patch(before, after, reload, refill):
    """At rest, the gap at the aim point survives a cold start only in the control."""
    size = 36*12*3
    if any(len(frame) != size for frame in (before, after, reload)):
        raise ValueError("incomplete surface crop")
    if after != reload:
        raise ValueError("shore changed on load")
    if refill:
        if before != after:
            raise ValueError("a hole appeared despite replenishment")
    elif sum(before[1::3])-sum(after[1::3]) < 35*36*12:
        raise ValueError("the withdrawn water did not leave a visible gap")


def check_pail_hint(raw, text):
    """Check word spacing, label backing and right margin at 480 x 272."""
    if len(raw) != 138*19*3:
        raise ValueError("incomplete bucket hint")
    stripe, blue = bytes.fromhex("ffdc80"), bytes.fromhex("182332")
    slots = set()
    for i in range(0, len(raw), 3):
        x = i//3 % 138
        color = raw[i:i+3]
        if color == b"\xff"*3 and 12 <= x < 12+8*len(text):
            slots.add((x-12)//8)
        elif color != (stripe if x < 4 else blue):
            raise ValueError("bucket hint exceeds its backing")
    if slots != {i for i, c in enumerate(text) if c != " "}:
        raise ValueError("unexpected bucket instruction")


def check_shore_images(dest, refill, dig=False, pail=None):
    def sample(label, crop="36:12:228:142"):
        return subprocess.check_output(["ffmpeg", "-v", "error", "-threads", "1",
                                        "-i", dest / f"{label}.png", "-vf", "crop="+crop,
                                        "-pix_fmt", "rgb24", "-f", "rawvideo", "-"], timeout=30)
    if dig:
        before = sample("fill-093")
        if before != sample("fill-110"):
            raise ValueError("water lost before direct mining")
        check_water_patch(before, sample("fill-126"), sample("pour-002"), bool(pail))
        if pail:
            for frame in (113, 116, 122, 126):
                check_pail_hint(sample(f"fill-{frame}", "138:19:326:205"),
                                "USE EMPTY PAIL" if 116 <= frame <= 122 else "AIM AT LAND")
    else:
        check_water_patch(sample("fill-093"), sample("fill-118"), sample("pour-002"), refill)


def run(source, radius, dest, refill, dig, pail):
    variant = f"shallows-{radius}" if radius else "stable"
    folder = ROOT / f"build/timing-ppsspp-{variant}-shore"
    if refill:
        folder = folder.with_name(folder.name + "-refill")
    if pail:
        folder = folder.with_name(folder.name + ("-water-pail" if pail == "all" else "-pail"))
    verify(folder, "farcraft-psp.prx")
    package = (folder / "EBOOT.PBP").read_bytes()
    digest = hashlib.sha256(package).hexdigest()
    dest.mkdir()
    print(variant, digest, flush=True)
    with TemporaryDirectory(dir=LOCAL) as tmp:
        mem = Path(tmp)
        (mem / "EBOOT.PBP").write_bytes(package)
        saves = mem / "PSP/FARCRAFT_PREVIEW"
        saves.mkdir(parents=True)
        first, second = saves / "A.FCS", saves / "B.FCS"
        first.write_bytes(source.read_bytes())
        for returning in [False, True]:
            previous, current = (second, first) if returning else (first, second)
            original = previous.read_bytes()
            leg(mem, dest, returning, radius, digest, refill, dig, pail)
            if previous.read_bytes() != original or set(saves.glob("*.FCS")) != {first, second}:
                raise ValueError("overwrote previous generation or another world")
            (dest / ("flow.fcs" if returning else "sea.fcs")).write_bytes(current.read_bytes())
    check_shore_images(dest, refill, dig, pail)
    extra = ["--dig"] if dig else []
    feature = {None: "sea-refill", "sea": "sea-pail", "all": "water-pail"}[pail]
    flags = ["--features", feature] if refill else []
    subprocess.run(["cargo", "run", *flags, "--quiet", "--locked", "--manifest-path",
                    ROOT / "engine/Cargo.toml", "--example", "first_tools", "--", "--shore",
                    source, dest / "sea.fcs", dest / "flow.fcs", *extra], check=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path, help="forged.fcs or armored.fcs from check_demo.py")
    parser.add_argument("--radius", type=int, choices=(0, 4, 8), action="append")
    parser.add_argument("--refill", action="store_true", help="isolated reservoir experiment at 4 m")
    parser.add_argument("--dig", action="store_true", help="mine the replenished source with L")
    rules = parser.add_mutually_exclusive_group()
    rules.add_argument("--pail", action="store_const", const="sea", help="bucket for natural seawater")
    rules.add_argument("--water-pail", dest="pail", action="store_const", const="all",
                       help="bucket for both natural and placed water sources")
    args = parser.parse_args()
    if (args.dig or args.pail) and not args.refill:
        parser.error("mining and bucket rule comparisons require --refill")
    if args.refill:
        if args.radius:
            parser.error("--refill already selects 4 m")
        args.radius = [4]
    os.umask(0o077)
    source = args.source.resolve()
    data = source.read_bytes()
    root = ROOT / "results/screenshots" / f"shore-{secrets.token_hex(4)}"
    root.mkdir()
    print(root, flush=True)
    reference = None
    for radius in dict.fromkeys(args.radius or (0, 4, 8)):
        run(source, radius, root / str(radius), args.refill, args.dig, args.pail)
        current = [(root / str(radius) / f).read_bytes() for f in ("sea.fcs", "flow.fcs")]
        if reference is not None and current != reference:
            raise ValueError("renderer changed the saved world or elapsed ticks")
        reference = current
        if source.read_bytes() != data:
            raise ValueError("changed the workshop save")


if __name__ == "__main__":
    main()
