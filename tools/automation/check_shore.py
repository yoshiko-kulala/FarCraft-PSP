"""Replay the normal first_bucket save in an isolated PPSSPP controller build."""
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


def check_stage(log, radius):
    lines = log.splitlines()
    if lines.count("FC SHORE") != 1 or "FC EXIT" not in lines:
        raise ValueError("missing shore controller or clean exit")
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


def leg(mem, dest, returning, radius, digest):
    name = "pour" if returning else "fill"
    # SELECT is never injected. Resume, save and leave through the real menus.
    seconds = 4 if returning else 6.5
    keys = [LOAD]
    for i, mask in enumerate((8, 64, 64, 64, 16384, 8, 8, 16, 16384)):
        keys.append(f"{8.4+seconds+i*0.4:.2f}:{mask}:0.1")
    frames = int(seconds*20)
    shots = [f"{8.42+i/20:.2f}:{dest}/{name}-{i:03}.png" for i in range(frames)]
    shots.append(f"{8.4+seconds+1.92:.2f}:{dest}/{name}-saved.png")
    with (dest / f"{name}.log").open("wb") as log:
        subprocess.run([LOCAL / "squashfs-root/bin/PPSSPPHeadless", "--graphics=software",
                        f"--memstick={mem}", "--timeout-emulated=21", "--press="+",".join(keys),
                        "--screenshot-at="+",".join(shots), mem / "EBOOT.PBP"],
                       cwd=mem, env=dict(os.environ, HOME=str(mem)), timeout=240,
                       stdout=log, stderr=subprocess.STDOUT, check=True)
    trace = (dest / f"{name}.log").read_bytes()
    text = trace.decode()
    size = check_stage(text, radius)
    if (mem / "PSP/FARCRAFT_DEV").exists() or any(
            not (dest / f"{name}-{i:03}.png").is_file() for i in range(frames)):
        raise RuntimeError("unexpected storage or missing captures")
    save_play(dest, name, trace, "stable", digest)
    rows = parse_play(text, "stable")
    if {r["segment"] for r in rows} != {1, 2, 3}:
        raise ValueError("unexpected menu transitions")
    motion = [r for r in rows if r["segment"] == 2]
    totals = summary(motion)
    totals["covered_frames"] = check_coverage(motion, returning)
    if abs(totals["elapsed_us"]/1e6-seconds) > 0.25:
        raise ValueError("interrupted playback")
    totals.update(surface_bytes=size, radius=radius, sha256=digest)
    (dest / f"{name}-active.json").write_text(json.dumps(totals, indent=2)+"\n")
    print(name, totals["frames"], "exchanges", round(totals["fps"], 2), "fps", size, "B", flush=True)


def run(source, radius, dest):
    variant = f"shallows-{radius}" if radius else "stable"
    folder = ROOT / f"build/timing-ppsspp-{variant}-shore"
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
            leg(mem, dest, returning, radius, digest)
            if previous.read_bytes() != original or set(saves.glob("*.FCS")) != {first, second}:
                raise ValueError("overwrote previous generation or another world")
            (dest / ("flow.fcs" if returning else "sea.fcs")).write_bytes(current.read_bytes())
    subprocess.run(["cargo", "run", "--quiet", "--locked", "--manifest-path",
                    ROOT / "engine/Cargo.toml", "--example", "first_tools", "--", "--shore",
                    source, dest / "sea.fcs", dest / "flow.fcs"], check=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path, help="forged.fcs from check_demo.py --group first_bucket")
    parser.add_argument("--radius", type=int, choices=(0, 4, 8), action="append")
    args = parser.parse_args()
    os.umask(0o077)
    source = args.source.resolve()
    data = source.read_bytes()
    root = ROOT / "results/screenshots" / f"shore-{secrets.token_hex(4)}"
    root.mkdir()
    print(root, flush=True)
    reference = None
    for radius in dict.fromkeys(args.radius or (0, 4, 8)):
        run(source, radius, root / str(radius))
        current = [(root / str(radius) / f).read_bytes() for f in ("sea.fcs", "flow.fcs")]
        if reference is not None and current != reference:
            raise ValueError("renderer changed the saved world or elapsed ticks")
        reference = current
        if source.read_bytes() != data:
            raise ValueError("changed the workshop save")


if __name__ == "__main__":
    main()
