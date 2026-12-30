"""A/B compare real WORLD loads inside temporary PPSSPP memory sticks."""
import argparse
import os
import secrets
import struct
import subprocess
from pathlib import Path
from tempfile import TemporaryDirectory
import zlib

from run_benchmark import LOCAL, ROOT, verify

CASES = ("kit", "lamp_room", "foundry", "landmarks", "joint")
VARIANTS = ("full", "reuse")


def metrics(log, mode, case):
    rows = [row.split()[2:] for row in log.splitlines() if row.startswith("FC RESTORE ")]
    if len(rows) != 1 or len(rows[0]) != 6 or rows[0][0] != mode or "FC EXIT" not in log:
        raise ValueError("expected one completed restore in the selected build")
    kept, built, rejected, loading, total = map(int, rows[0][1:])
    if rejected or min(kept, built) < 0 or kept + built != 169 or not 0 < loading < total:
        raise ValueError("missing chunks, rejected work or invalid timing")
    # joint uses the classic generator, the starting island uses islands.
    if (kept == 0) != (mode == "full" or case == "joint"):
        raise ValueError("unexpected reuse or fallback")
    if mode in ("reuse", "far") and case == "kit" and kept != 160:
        raise ValueError("one edited chunk must dirty its eight neighbors")
    far = [row for row in log.splitlines() if row.startswith("FC HORIZON ")]
    expected = 0 if case == "joint" else 361
    if far != ([f"FC HORIZON {expected}"] if mode == "far" else []):
        raise ValueError("missing far patches or stale horizon reused")
    return kept, built, loading, total


def run(case, mode, dest, source):
    pbp = ROOT / "build" / f"restore-{mode}" / "EBOOT.PBP"
    verify(pbp.parent, "farcraft-psp.prx")
    with TemporaryDirectory(dir=LOCAL) as tmp:
        base = Path(tmp) / "PSP/FARCRAFT_DEV"
        base.mkdir(parents=True)
        (base / "A.FCS").write_bytes(source)
        # Save while paused. Resume after verification to see the unobscured view.
        buttons = [(2.8, 8), (3.1, 64), (3.4, 64), (3.7, 64), (4.0, 64),
                   (4.3, 16384), (4.6, 16384), (8.7, 16), (9.0, 16384),
                   (10.4, 8), (11.1, 8), (11.4, 16), (11.7, 16384)]
        keys = ",".join(f"{t}:{k}:0.1" for t, k in buttons)
        screens = [(8.5, "loaded"), (10.1, "saved"), (10.8, "world")]
        files = [dest / f"{case}-{mode}-{key}.png" for _, key in screens]
        shots = ",".join(f"{t}:{p}" for (t, _), p in zip(screens, files))
        log = dest / f"{case}-{mode}.log"
        with log.open("wb") as output:
            subprocess.run([LOCAL / "squashfs-root/bin/PPSSPPHeadless", "--graphics=software",
                            f"--memstick={tmp}", "--timeout-emulated=14",
                            f"--press={keys}", f"--screenshot-at={shots}", pbp],
                           env=dict(os.environ, HOME=tmp), cwd=tmp, check=True, timeout=240,
                           stdout=output, stderr=subprocess.STDOUT)
        result = metrics(log.read_text(), mode, case)
        expected = bytearray(source)
        struct.pack_into("<I", expected, 8, 2)
        struct.pack_into("<I", expected, len(expected)-4, zlib.crc32(expected[:-4]))
        if {f.name: f.read_bytes() for f in base.iterdir()} != {"A.FCS": source, "B.FCS": expected}:
            raise ValueError(f"{case} {mode}: save or original changed")
        print(case, mode, *result, len(expected), "bytes exact", flush=True)
        frames = [p.read_bytes() for p in files]
        if len(set(frames)) != 3 or any(not v.startswith(b"\x89PNG") for v in frames):
            raise ValueError(f"{case} {mode}: missing or stale screen")
        return frames


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--case", choices=CASES, action="append")
    parser.add_argument("--far", action="store_true",
                        help="also compare reuse of the 512 m natural horizon")
    args = parser.parse_args()
    cases = args.case or CASES
    modes = VARIANTS + ("far",) if args.far else VARIANTS
    os.umask(0o077)
    dest = ROOT / "results/screenshots" / f"restore-{secrets.token_hex(4)}"
    dest.mkdir(parents=True)
    print(dest, flush=True)
    examples = [part for name in cases for part in ("--example", name)]
    subprocess.run(["cargo", "build", "--locked", "--quiet", "--release",
                    "--manifest-path", "engine/Cargo.toml", *examples], check=True, cwd=ROOT)
    for case in cases:
        with TemporaryDirectory(dir=LOCAL) as tmp:
            fixture = Path(tmp) / "initial.fcs"
            subprocess.run([ROOT / "engine/target/release/examples" / case, fixture], check=True, cwd=ROOT)
            source = fixture.read_bytes()
        full = run(case, "full", dest, source)
        for mode in modes[1:]:
            if full != run(case, mode, dest, source):
                raise ValueError(f"{case} {mode} screenshots differ")
        print(case, "all three PNG files identical across", *modes, flush=True)


if __name__ == "__main__":
    main()
