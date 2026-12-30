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


def pressure_metrics(log, mode, reference, require_exit=True):
    rows = [line.split()[2:] for line in log.splitlines() if line.startswith("FC RESTORE ")]
    detail = [line.split()[2:] for line in log.splitlines() if line.startswith("FC DETAIL ")]
    if (len(rows) != 1 or len(rows[0]) != 6 or rows[0][0] != mode or (require_exit and "FC EXIT" not in log)
            or len(detail) != 1 or len(detail[0]) != 5):
        raise ValueError("incomplete pressure measurement")
    kept, built, rejected, loading, total = map(int, rows[0][1:])
    peak, packed, planned, quads, fallback = map(int, detail[0])
    limit = 8 << 20
    reserve = [line for line in log.splitlines() if line.startswith("FC RESERVE ")]
    if mode in ("repeat", "reserve"):
        active = peak > limit
        vertices = 81 if active else 256
        if reserve != [f"FC RESERVE {int(active)} {361*vertices*8}"]:
            raise ValueError("far buffer does not cover the detail reserve")
        if active:
            limit += 448 << 10
    elif reserve:
        raise ValueError("unexpected reserve on baseline")
    if (kept != 0 or min(built, rejected, packed, planned, quads) < 0 or built + rejected != 169 or not 0 < loading < total
            or fallback != rejected or not 0 < peak <= limit
            or [built, rejected, peak, packed, planned, quads] != reference):
        raise ValueError(f"load {rows}, detail {detail}, PC {reference}")
    return built, rejected, peak, packed, planned, quads, loading, total


def turn_metrics(log, reference, defer):
    rows = [line.split()[2:] for line in log.splitlines() if line.startswith("FC QUEUE ")]
    if len(rows) != 1 or len(rows[0]) != 7:
        raise ValueError("missing final queue counters")
    built, rejected, pending, fallback, survey, mesh, late = map(int, rows[0])
    extra = rejected - reference[1]
    if (built != reference[0] or fallback != reference[1] or pending > fallback
            or min(pending, survey, mesh, late, extra) < 0
            or (defer and (extra or pending or late or survey or mesh))
            or (not defer and min(extra, late, survey, mesh) == 0)):
        raise ValueError(f"unexpected queue after rotation {rows}")
    return extra, pending, survey, mesh, late


def run(case, mode, dest, source, reference=None, turn=False):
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
        extra = 6 if reference is not None else 0
        if turn:
            buttons = buttons[:-3] + [(11.0, 8192, 3.0), (14.7, 8), (15.0, 16), (15.3, 16384)]
        keys = ",".join(f"{t+extra if t > 5 else t}:{k}:{length[0] if length else 0.1}"
                        for t, k, *length in buttons)
        screens = [(8.5+extra, "loaded"), (10.1+extra, "saved"), (10.8+extra, "world")]
        if turn:
            screens.extend([(12.5+extra, "moving"), (14.5+extra, "turned")])
        files = [dest / f"{case}-{mode}-{key}.png" for _, key in screens]
        shots = ",".join(f"{t}:{p}" for (t, _), p in zip(screens, files))
        log = dest / f"{case}-{mode}.log"
        with log.open("wb") as output:
            subprocess.run([LOCAL / "squashfs-root/bin/PPSSPPHeadless", "--graphics=software",
                            f"--memstick={tmp}", f"--timeout-emulated={(17 if turn else 14)+extra}",
                            f"--press={keys}", f"--screenshot-at={shots}", pbp],
                           env=dict(os.environ, HOME=tmp), cwd=tmp, check=True, timeout=240,
                           stdout=output, stderr=subprocess.STDOUT)
        result = (metrics(log.read_text(), mode, case) if reference is None
                  else pressure_metrics(log.read_text(), mode, reference))
        expected = bytearray(source)
        struct.pack_into("<I", expected, 8, 2)
        struct.pack_into("<I", expected, len(expected)-4, zlib.crc32(expected[:-4]))
        if {f.name: f.read_bytes() for f in base.iterdir()} != {"A.FCS": source, "B.FCS": expected}:
            raise ValueError(f"{case} {mode}: save or original changed")
        print(case, mode, *result, len(expected), "bytes exact", flush=True)
        frames = [p.read_bytes() for p in files]
        if turn:
            values = turn_metrics(log.read_text(), reference, mode == "reserve")
            print(mode, "extra rejects, pending, survey us, mesh us, late", *values, flush=True)
        if len(set(frames)) != len(screens) or any(not v.startswith(b"\x89PNG") for v in frames):
            raise ValueError(f"{case} {mode}: missing or stale screen")
        return frames


def cycle_metrics(log, references, cycles):
    if log.splitlines().count("FC EXIT") != 1:
        raise ValueError("cycle did not exit normally")
    loads = log.split("FC RESTORE ")[1:]
    if len(loads) != cycles * len(references):
        raise ValueError("incomplete island cycle")
    samples = []
    for i, segment in enumerate(loads):
        slot = i % len(references)
        memory = [v.split()[2:] for v in segment.splitlines() if v.startswith("FC SPACE ")]
        if len(memory) != 1 or len(memory[0]) != 3:
            raise ValueError("missing memory sample")
        world, free, largest = map(int, memory[0])
        if world != slot or not 0 < largest <= free:
            raise ValueError("wrong slot or invalid memory sample")
        pressure_metrics("FC RESTORE " + segment, "reserve", references[slot], require_exit=False)
        samples.append((free, largest))
    return samples


def run_cycle(mode, dest):
    # A, C and E occupy three different slots. First load the world
    # that cannot fit, then visit both layouts, then repeat in-process.
    demo = mode == "demo"
    pbp = ROOT / "build" / ("demo-ppsspp" if demo else "restore-reserve") / "EBOOT.PBP"
    verify(pbp.parent, "farcraft-psp.prx")
    if demo and pbp.read_bytes() != (ROOT / "build/demo/EBOOT.PBP").read_bytes():
        raise ValueError("staged PBP differs from demo")
    with TemporaryDirectory(dir=LOCAL) as tmp:
        base = Path(tmp) / "PSP/FARCRAFT_DEV"
        base.mkdir(parents=True)
        references = []
        for slot, count in zip("ACE", (224, 175, 192)):
            rows = subprocess.check_output([ROOT / "engine/target/release/examples/mesh_pressure",
                                            base / f"{slot}.FCS", str(count), "--reserve"], text=True)
            references.append([int(v) for v in rows.splitlines()[1].split()])
        originals = {p.name: p.read_bytes() for p in base.iterdir()}
        keys = []
        shots = []
        names = []
        cycles = 2 if demo else 4
        for step in range(cycles*3):
            start = 2.8 + step * 9.5
            buttons = [8, 64, 64, 64, 64] + ([32] if step else []) + [16384, 16384]
            keys.extend(f"{start+0.3*j:.1f}:{key}:0.1" for j, key in enumerate(buttons))
            keys.append(f"{start+8.1:.1f}:8:0.1")
            names.append(dest / f"cycle-{step}.png")
            shots.append(f"{start+8.6:.1f}:{names[-1]}")
        end = 2.8 + 9.5*3*cycles
        keys.extend(f"{end+0.3*j:.1f}:{button}:0.1" for j, button in enumerate([8, 16, 16384]))
        log = dest / "cycle.log"
        with log.open("wb") as output:
            subprocess.run([LOCAL / "squashfs-root/bin/PPSSPPHeadless", "--graphics=software",
                            f"--memstick={tmp}", f"--timeout-emulated={int(end)+4}",
                            "--press="+",".join(keys), "--screenshot-at="+",".join(shots), pbp],
                           env=dict(os.environ, HOME=tmp), cwd=tmp, check=True, timeout=360,
                           stdout=output, stderr=subprocess.STDOUT)
        if {p.name: p.read_bytes() for p in base.iterdir()} != originals:
            raise ValueError("island cycle changed a source file")
        trace = log.read_text()
        if trace.splitlines().count("FC EXIT") != 1:
            raise ValueError("missing FC EXIT")
        if not demo:
            samples = cycle_metrics(trace, references, cycles)
            print("free bytes, largest free block", samples, flush=True)
            free = [total for total, _ in samples]
            if free != free[:3]*cycles:
                raise ValueError("less or more free memory on revisit")
            # The first cycle starts in the game's empty world. Compare
            # contiguous extents when re-entering from the same dense world.
            if samples[3:] != samples[3:6]*(cycles-1):
                raise ValueError("largest block not stable after the first cycle")
        frames = [p.read_bytes() for p in names]
        if (any(not v.startswith(b"\x89PNG") for v in frames) or len(set(frames)) != 3
                or frames[:3]*cycles != frames):
            raise ValueError("wrong or stale view after island cycle")
        print(mode, f"3 slots, {3*cycles} loads, matched repeated frames, original files unchanged")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--case", choices=CASES, action="append")
    parser.add_argument("--far", action="store_true",
                        help="also compare reuse of the 512 m natural horizon")
    parser.add_argument("--reserve", action="store_true",
                        help="compare planned meshes against borrowing space from a smaller far grid")
    parser.add_argument("--cycle", choices=("demo", "reserve"),
                        help="repeat loads of three isolated dense islands in one process, without saving")
    parser.add_argument("--turn", action="store_true",
                        help="compare retry policies on a saturated island during a three-second turn")
    parser.add_argument("--pressure", action="append", type=int, choices=(96, 128, 175, 192, 224),
                        help="isolated blocks per chunk under an 8 MiB detail limit")
    args = parser.parse_args()
    if args.cycle and (args.pressure or args.far or args.case or args.reserve or args.turn):
        parser.error("--cycle uses its own three slots")
    if args.turn:
        if args.pressure or args.far or args.case or args.reserve:
            parser.error("--turn uses its own dense island and retry policies")
        args.reserve = True
        args.pressure = [224]
    if args.reserve and not args.pressure:
        parser.error("--reserve requires --pressure")
    if not args.reserve and 224 in (args.pressure or []):
        parser.error("use --reserve with 224")
    if args.pressure and (args.far or args.case):
        parser.error("--pressure has separate full, packed and planned builds")
    cases = args.case or CASES
    modes = VARIANTS + ("far",) if args.far else VARIANTS
    os.umask(0o077)
    dest = ROOT / "results/screenshots" / f"restore-{secrets.token_hex(4)}"
    dest.mkdir(parents=True)
    print(dest, flush=True)
    if args.pressure or args.cycle:
        subprocess.run(["cargo", "build", "--locked", "--quiet", "--release", "--manifest-path",
                        "engine/Cargo.toml", "--example", "mesh_pressure"], check=True, cwd=ROOT)
        if args.cycle:
            run_cycle(args.cycle, dest)
            return
        for n in args.pressure:
            with TemporaryDirectory(dir=LOCAL) as tmp:
                path = Path(tmp) / "initial.fcs"
                rows = subprocess.check_output([ROOT / "engine/target/release/examples/mesh_pressure",
                                                path, str(n), *(["--reserve"] if args.reserve else [])],
                                               text=True, cwd=ROOT)
                reference = [list(map(int, row.split())) for row in rows.splitlines()]
                source = path.read_bytes()
            if args.reserve:
                planned, reserve = reference
                if ((reserve[1] > 0) != (n == 224) or (planned[1] > 0) != (n >= 192)
                        or (n >= 192 and reserve[1] >= planned[1])):
                    raise ValueError("unexpected PC reserve coverage")
                if args.turn:
                    before = run(f"dense{n}", "repeat", dest, source, reserve, turn=True)
                    after = run(f"dense{n}", "reserve", dest, source, reserve, turn=True)
                    if before[:3] != after[:3]:
                        raise ValueError("different scene before turn")
                    print(n, "moving and final PNGs match", [a == b for a, b in zip(before[3:], after[3:])])
                    continue
                before = run(f"dense{n}", "planned", dest, source, planned)
                after = run(f"dense{n}", "reserve", dest, source, reserve)
                if not planned[1] and before != after:
                    raise ValueError("reserve changed an island that fits")
                print(n, sum(a != b for a, b in zip(before, after)), "different PNGs", flush=True)
                continue
            control, packed, planned = reference
            if ((packed[1] != 0) != (n == 192) or packed[1] > control[1]
                    or control[3:5] != [0, 0] or packed[3] == 0 or packed[4] != 0
                    or planned[:2] != packed[:2] or planned[4] == 0 or planned[5] != packed[5]):
                raise ValueError("unexpected PC detail coverage")
            full = run(f"dense{n}", "full", dest, source, control)
            trial = run(f"dense{n}", "packed", dest, source, packed)
            if trial != run(f"dense{n}", "planned", dest, source, planned):
                raise ValueError("planned faces changed an accepted mesh")
            if not control[1] and full != trial:
                raise ValueError("altered complete scene")
            print(n, sum(a != b for a, b in zip(full, trial)), "different PNGs", flush=True)
        return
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
