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
    if mode in ("early", "early-align", "early-words", "early-five"):
        mode = "spans"  # Require the same physical memory checks after matching the build.
    limit = (32 if mode in ("reference", "frustum") else 8) << 20
    reserve = [line for line in log.splitlines() if line.startswith("FC RESERVE ")]
    if mode in ("repeat", "reserve", "shared", "windowed", "spans", "reference", "frustum"):
        active = peak > limit
        vertices = 81 if active else 256
        if reserve != [f"FC RESERVE {int(active)} {361*vertices*8}"]:
            raise ValueError("far buffer does not cover the detail reserve")
        if active:
            limit += 448 << 10
    elif reserve:
        raise ValueError("unexpected reserve on baseline")
    if mode == "spans":
        parts = [line for line in log.splitlines() if line.startswith("FC PARTS ")]
        if (len(reference) != 10 or parts != [f"FC PARTS {reference[8]} {reference[9]}"]
                or not 0 <= reference[8] <= reference[6] or not 0 <= reference[9] < peak
                or bool(reference[8]) != bool(reference[9])):
            raise ValueError("private span count or vertex bytes differ from PC")
        reference = reference[:8]
    if mode in ("shared", "windowed", "spans", "reference", "frustum"):
        layers = [line for line in log.splitlines() if line.startswith("FC LAYERS ")]
        if len(reference) != 8 or layers != [f"FC LAYERS {reference[6]} {reference[7]}"]:
            raise ValueError("shared layer count or capacity differs from PC")
        if not 0 <= reference[6] <= built or not 0 <= reference[7] < peak or bool(reference[6]) != bool(reference[7]):
            raise ValueError("invalid shared layer usage")
        reference = reference[:6]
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


def display_metrics(log):
    rows = [row.split()[2:] for row in log.splitlines() if row.startswith("FC DISPLAY ")]
    if len(rows) != 1 or len(rows[0]) != 5:
        raise ValueError("missing active play counters")
    frames, us, size, calls, faces = map(int, rows[0])
    if (min(frames, size, calls, faces) <= 0 or us < 3_000_000 or size > 100 * 1024
            or size % 4 or calls > faces):
        raise ValueError("empty or over-budget terrain during rotation")
    return frames, us, size, calls, faces


def camera_bits(log):
    rows = [line.split()[2:] for line in log.splitlines() if line.startswith("FC CAMERA ")]
    if len(rows) != 1 or len(rows[0]) != 2:
        raise ValueError("missing final camera angle")
    bits = struct.pack("<II", *map(int, rows[0]))
    yaw, pitch = struct.unpack("<ff", bits)
    if not (-4 <= yaw <= 4 and -1.5 <= pitch <= 1.5):
        raise ValueError("invalid camera")
    return bits


def compare_endpoints(case, dest, source, references):
    # Variable swap rates can change how many input ticks see a held button.
    # Replay both actual endpoints in fixed views of this disposable FCS.
    modes = tuple(references)
    angles = [camera_bits((dest / f"{case}-{mode}.log").read_text()) for mode in modes]
    print(case, "yaw and pitch", [struct.unpack("<ff", a) for a in angles], flush=True)
    for index, bits in enumerate(dict.fromkeys(angles)):
        fixture = bytearray(source)
        fixture[48:56] = bits
        struct.pack_into("<I", fixture, len(fixture)-4, zlib.crc32(fixture[:-4]))
        name = f"{case}-angle{index}"
        images = [run(name, mode, dest, fixture, references[mode]) for mode in modes]
        for mode in modes:
            if camera_bits((dest / f"{name}-{mode}.log").read_text()) != bits:
                raise ValueError("camera moved during fixed view")
        if images[0] != images[1]:
            raise ValueError(f"{name}: different images at equal camera angles")
        print(name, "three fixed PNGs matched", flush=True)


def run(case, mode, dest, source, reference=None, play=None):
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
        still = play == "still"
        if play:
            rotation = [] if still else [(11.0, 8192, 3.0)]
            buttons = buttons[:-3] + rotation + [(14.7, 8), (15.0, 16), (15.3, 16384)]
        keys = ",".join(f"{t+extra if t > 5 else t}:{k}:{length[0] if length else 0.1}"
                        for t, k, *length in buttons)
        screens = [(8.5+extra, "loaded"), (10.1+extra, "saved"), (10.8+extra, "world")]
        if still:
            screens = screens[:2] + [((166+i)/10, f"fixed-{i:02}") for i in range(40)]
        elif play == "film":
            screens.extend([((166+i)/10, f"turn-{i:02}") for i in range(40)])
        elif play == "align":
            # A screenshot request samples the front buffer. Also take its
            # neighbors so a one-swap offset is visible in the comparison.
            screens.extend([(round(12.5+extra+i/50, 2), f"mid-{i+5:02}") for i in range(-5, 6)])
            screens.append((14.5+extra, "turned"))
        elif play:
            screens.extend([(12.5+extra, "moving"), (14.5+extra, "turned")])
        files = [dest / f"{case}-{mode}-{key}.png" for _, key in screens]
        shots = ",".join(f"{t}:{p}" for (t, _), p in zip(screens, files))
        log = dest / f"{case}-{mode}.log"
        with log.open("wb") as output:
            subprocess.run([LOCAL / "squashfs-root/bin/PPSSPPHeadless", "--graphics=software",
                            f"--memstick={tmp}", f"--timeout-emulated={(17 if play else 14)+extra}",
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
        if still and camera_bits(log.read_text()) != source[48:56]:
            raise ValueError("camera changed during stationary comparison")
        if play:
            display = display_metrics(log.read_text())
            print(mode, "frames, elapsed us, peak list bytes, peak draws, peak faces", *display, flush=True)
        if play == "retry":
            values = turn_metrics(log.read_text(), reference, mode == "reserve")
            print(mode, "extra rejects, pending, survey us, mesh us, late", *values, flush=True)
        distinct = frames[:3] if still or play == "film" else frames
        if play == "film" and len(set(frames[3:])) < 20:
            raise ValueError("too few distinct frames in the recorded turn")
        if play == "align":
            if len(set(frames[3:-1])) < 3:
                raise ValueError("too few distinct views during rotation")
            distinct = frames[:3]+[frames[8], frames[-1]]
        if len(set(distinct)) != len(distinct) or any(not v.startswith(b"\x89PNG") for v in frames):
            raise ValueError(f"{case} {mode}: missing or stale screen")
        return frames


def heading(source, ticks):
    # Reproduce Player::look for this fixture (sensitivity 3, CIRCLE).
    # Round each operation to binary32, including wraparound at pi.
    def single(x):
        return struct.unpack("<f", struct.pack("<f", x))[0]
    pi = single(3.141592653589793)
    step = single(3 * single(0.013))
    yaw, = struct.unpack_from("<f", source, 48)
    for _ in range(ticks):
        yaw = single(yaw + step)
        if yaw > pi:
            yaw = single(yaw - 2*pi)
    return struct.pack("<f", yaw) + source[52:56]


def replay_midpoints(dest, previous, source, full, parts):
    # The two center samples have the sun centered at x=239 and x=231.
    # These are candidate input counts, accepted only on a full PNG match.
    for mode, ticks in (("frustum", 86), ("spans", 87)):
        original = (previous / f"varied224-{mode}-mid-05.png").read_bytes()
        name = f"heading{ticks}"
        fixture = bytearray(source)
        fixture[48:56] = heading(source, ticks)
        struct.pack_into("<I", fixture, len(fixture)-4, zlib.crc32(fixture[:-4]))
        for renderer, stats in (("frustum", full), ("spans", parts)):
            frames = run(name, renderer, dest, fixture, stats)
            if camera_bits((dest / f"{name}-{renderer}.log").read_text()) != fixture[48:56]:
                raise ValueError("camera changed during fixed heading replay")
            if frames[2] != original:
                raise ValueError(f"{renderer}: heading {ticks} did not reproduce {mode} midpoint")
        print(mode, "midpoint reproduced on both renderers at tick", ticks, flush=True)


def run_early(dest, still, turn, scatter, compare_words, compare_runs):
    blocks = compare_runs or 224
    case = f"scatter{blocks}" if scatter else "varied224"
    control, trial = ("early-words", "early-five") if compare_runs else ("spans", "early")
    play = "film" if turn else "still" if still else None
    with TemporaryDirectory(dir=LOCAL) as tmp:
        path = Path(tmp) / "initial.fcs"
        rows = subprocess.check_output([ROOT / "engine/target/release/examples/mesh_pressure",
                                        path, str(blocks), "--five" if compare_runs else "--early",
                                        "--scatter" if scatter else "--vary"],
                                       text=True, cwd=ROOT)
        old, early, full = [list(map(int, row.split())) for row in rows.splitlines()]
        source = path.read_bytes()
    expected = (11 if blocks == 256 else 0) if compare_runs else (2 if scatter else 0)
    if (old[:2] != [169 - expected, expected]
            or early[:2] != [169, 0] or early[:2] != full[:2] or early[5] != full[5]
            or early[2] >= old[2] or min(early[6:]) <= 0 or early[6] <= old[6]):
        raise ValueError("early sharing did not reduce peak bytes and cover the entire island")
    if compare_words:
        standard = run(case, "early", dest, source, early)
        for mode in ("early-align", "early-words"):
            if run(case, mode, dest, source, early) != standard:
                raise ValueError(f"{mode} changed the loaded island")
        print(case, "all three captures match for unaligned, aligned and word comparisons", flush=True)
        return
    before = run(case, control, dest, source, old, play)
    after = run(case, trial, dest, source, early, play)
    reference = run(case, "frustum", dest, source, full, play)
    static = 3 if turn else len(reference)
    if after[:static] != reference[:static]:
        raise ValueError("different geometry at the initial viewpoint")
    if expected and before[2] == reference[2]:
        raise ValueError("missing warning on overflow")
    if not expected and before[:static] != after[:static]:
        raise ValueError("unchanged coverage but static images differ")
    print(case, static, "static captures match the 32 MiB reference", flush=True)
    if turn:
        print(case, "turn frames matching the reference at the same requested time",
              sum(a == b for a, b in zip(after[3:], reference[3:])), "of 40", flush=True)
        compare_endpoints(case, dest, source, {"frustum": full, trial: early})


def run_spans(dest, still, turn, scatter, equal_cull, midpoint):
    with TemporaryDirectory(dir=LOCAL) as tmp:
        path = Path(tmp) / "varied.fcs"
        rows = subprocess.check_output([ROOT / "engine/target/release/examples/mesh_pressure",
                                        path, "224", "--spans",
                                        "--scatter" if scatter else "--vary"], text=True, cwd=ROOT)
        original, parts, full = [list(map(int, row.split())) for row in rows.splitlines()]
        source = path.read_bytes()
    if (original[1] <= 0 or original[6:] != [0, 0] or parts[0] <= original[0]
            or parts[2] >= original[2] or min(parts[6:]) <= 0
            or full[:2] != [169, 0] or full[6:] != [0, 0]):
        raise ValueError("missing relief or wrong source mesh for distinct materials")
    if scatter:
        if not (0 < parts[1] < original[1] and original[5] < parts[5] < full[5]):
            raise ValueError("scattered materials must exercise the fallback")
        images = [run("scatter224", mode, dest, source, stats)
                  for mode, stats in (("windowed", original), ("spans", parts), ("reference", full))]
        # Missing chunks can all sit outside the frustum. The HUD warning
        # still has to distinguish either limited view from the reference.
        if any(frames[2] == images[2][2] for frames in images[:2]):
            raise ValueError("missing visible warning for scattered materials")
        return
    if parts[:2] != [169, 0] or parts[5] != full[5]:
        raise ValueError("partial sharing lost geometry")
    if midpoint:
        replay_midpoints(dest, midpoint, source, full, parts)
        return
    play = "layers" if turn else "still" if still else None
    case = "varied224"
    if equal_cull:
        # Compare complete terrain in both cases, varying only its storage
        # and the commands needed to submit the same selected faces.
        if turn:
            play = "align"
        a = run(case, "frustum", dest, source, full, play)
        b = run(case, "spans", dest, source, parts, play)
        logs = [(dest / f"{case}-{mode}.log").read_text() for mode in ("frustum", "spans")]
        if turn:
            if a[:3] != b[:3]:
                raise ValueError("different held views with equal frustum cuts")
            compare_endpoints(case, dest, source, {"frustum": full, "spans": parts})
            print("paired mid-turn samples", sum(x == y for x, y in zip(a[3:-1], b[3:-1])), "of 11")
            for key, left, right in (("frustum", a, b), ("spans", b, a)):
                offsets = [20*(i-5) for i, v in enumerate(right[3:-1]) if v == left[8]]
                print(key, "midpoint present on other build at offsets (ms)", offsets)
            if camera_bits(logs[0]) == camera_bits(logs[1]) and a[-1] != b[-1]:
                raise ValueError("different final images at the same yaw")
        else:
            if a != b:
                raise ValueError("image mismatch with equal frustum cuts")
            if still and display_metrics(logs[0])[-1] != display_metrics(logs[1])[-1]:
                raise ValueError("different peak face counts with equal frustum cuts")
            print("equal frustum, identical frames", len(a), flush=True)
        return
    old = run(case, "windowed", dest, source, original, play)
    expected = run(case, "reference", dest, source, full, play)
    actual = run(case, "spans", dest, source, parts, play)
    if actual[:3] != expected[:3] or (still and actual != expected):
        raise ValueError("partial sharing changed held camera images")
    if old[2] == expected[2]:
        raise ValueError("no visible change from missing geometry")
    print("material regions", parts[8], "local vertex bytes", parts[9],
          "reference image matches", sum(a == b for a, b in zip(actual, expected)), flush=True)
    if turn:
        compare_endpoints(case, dest, source, {"reference": full, "spans": parts})


def cycle_metrics(log, references, cycles, mode="reserve"):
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
        pressure_metrics("FC RESTORE " + segment, mode, references[slot], require_exit=False)
        samples.append((free, largest))
    return samples


def check_cycle_memory(samples, cycles):
    # Every load must restore the exact free total for its island.
    # A different preceding heap layout may initially affect the largest
    # extent. Require repeatable transitions and a stable final sequence.
    if len(samples) != cycles * 3 or cycles not in (4, 6):
        raise ValueError("incomplete memory series")
    free = [total for total, _ in samples]
    if free != free[:3]*cycles:
        raise ValueError("less or more free memory on revisit")
    observed = {}
    for step in range(1, len(samples)):
        key = step % 3, samples[step-1]
        if observed.setdefault(key, samples[step]) != samples[step]:
            raise ValueError("different largest block from the same previous sample")
    stable = 4 if cycles == 6 else 3
    if samples[-3*stable:] != samples[-3:] * stable:
        raise ValueError("largest block still changing between revisits")


def run_cycle(mode, dest):
    # A, C and E use separate slots. Alternate between a dense repeated
    # build, the ordinary grid and the borrowed grid in one process.
    demo = mode in ("demo", "demo-spans")
    spans = mode in ("spans", "demo-spans", "early")
    pbp = ROOT / "build" / ("demo-ppsspp" if demo else f"restore-{mode}") / "EBOOT.PBP"
    verify(pbp.parent, "farcraft-psp.prx")
    if demo and pbp.read_bytes() != (ROOT / "build/demo/EBOOT.PBP").read_bytes():
        raise ValueError("staged PBP differs from demo")
    with TemporaryDirectory(dir=LOCAL) as tmp:
        base = Path(tmp) / "PSP/FARCRAFT_DEV"
        base.mkdir(parents=True)
        references = []
        policy = "--spans" if spans else "--shared" if mode in ("shared", "windowed") else "--reserve"
        pattern = "--vary"
        if mode == "early":
            policy, pattern = "--early", "--scatter"
        for slot, count in zip("ACE", (224, 175, 192)):
            rows = subprocess.check_output([ROOT / "engine/target/release/examples/mesh_pressure",
                                            base / f"{slot}.FCS", str(count), policy,
                                            *([pattern] if spans and slot == "A" else [])], text=True)
            references.append([int(v) for v in rows.splitlines()[1].split()])
        originals = {p.name: p.read_bytes() for p in base.iterdir()}
        keys = []
        shots = []
        names = []
        cycles = 2 if demo else 6 if spans or mode in ("shared", "windowed") else 4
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
            samples = cycle_metrics(trace, references, cycles, mode)
            print("free bytes, largest free block", samples, flush=True)
            check_cycle_memory(samples, cycles)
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
    parser.add_argument("--cycle", choices=("demo", "demo-spans", "reserve", "shared", "windowed", "spans", "early"),
                        help="repeat loads of three isolated dense islands in one process, without saving")
    parser.add_argument("--compare-runs", type=int, choices=(224, 256),
                        help="with --early --scatter, compare two vs five runs for this many blocks per chunk")
    parser.add_argument("--compare-words", action="store_true",
                        help="with --early, test vertex alignment and word comparisons separately")
    parser.add_argument("--early", action="store_true",
                        help="compare two sharing thresholds and full geometry with identical culling")
    parser.add_argument("--spans", action="store_true",
                        help="compare partially matching layers with whole layers and a 32 MiB reference")
    parser.add_argument("--midpoint", type=Path, metavar="DIR",
                        help="with --spans, reproduce the mid-turn captures of an --equal-cull --turn run")
    parser.add_argument("--equal-cull", action="store_true",
                        help="compare --spans to a full 32 MiB reference with the same frustum cuts")
    parser.add_argument("--scatter", action="store_true",
                        help="with --spans or --early, spread material differences throughout the upper section")
    parser.add_argument("--windowed", action="store_true",
                        help="compare the same shared meshes with tighter frustum limits")
    parser.add_argument("--vary", action="store_true",
                        help="give each chunk a distinct material pattern with the same shape")
    parser.add_argument("--shared", action="store_true",
                        help="compare whole chunks with shared identical upper sections")
    play = parser.add_mutually_exclusive_group()
    play.add_argument("--turn", action="store_true",
                      help="rotate for three seconds after loading a dense island")
    play.add_argument("--still", action="store_true",
                      help="capture 40 identical-view samples at 10 Hz for the shared and windowed comparison")
    parser.add_argument("--pressure", action="append", type=int, choices=(96, 128, 175, 192, 224, 256, 350),
                        help="isolated blocks per chunk under an 8 MiB detail limit")
    args = parser.parse_args()
    if args.midpoint and (not args.spans or args.scatter or args.equal_cull or args.turn or args.still):
        parser.error("--midpoint requires --spans alone and a previous equal-cull rotation directory")
    if args.equal_cull and (not args.spans or args.scatter):
        parser.error("--equal-cull requires --spans without --scatter")
    if args.compare_runs and (not args.early or not args.scatter or args.compare_words):
        parser.error("--compare-runs requires --early --scatter without --compare-words")
    if args.compare_words and (not args.early or args.still or args.turn):
        parser.error("--compare-words requires --early, optionally with --scatter")
    if args.early and any((args.spans, args.pressure, args.windowed, args.shared, args.far,
                           args.cycle, args.case, args.reserve, args.vary)):
        parser.error("use --early alone or with --scatter, --turn or --still")
    if args.scatter and not args.early and (not args.spans or args.turn or args.still):
        parser.error("--scatter requires --spans alone")
    if args.spans and any((args.pressure, args.windowed, args.shared, args.far, args.cycle,
                           args.case, args.reserve, args.vary)):
        parser.error("--spans has its own material pattern, use alone or with --turn or --still")
    if args.still and not (args.windowed or args.spans or args.early):
        parser.error("use --still with --shared --windowed, --early or --spans")
    if args.windowed and not args.shared:
        parser.error("use --windowed with --shared")
    if args.vary and (not args.shared or args.pressure != [224]):
        parser.error("use --vary with --shared --pressure 224")
    if args.shared and (not args.pressure or args.cycle or args.reserve or args.far or args.case):
        parser.error("use --shared with --pressure only")
    if not args.shared and any(n > 224 for n in args.pressure or []):
        parser.error("use --shared for more than 224 blocks")
    if args.cycle and (args.pressure or args.far or args.case or args.reserve or args.turn):
        parser.error("--cycle uses its own three slots")
    if args.turn and not (args.shared or args.spans or args.early):
        if args.pressure or args.far or args.case or args.reserve:
            parser.error("--turn uses its own dense island and retry policies")
        args.reserve = True
        args.pressure = [224]
    if args.reserve and not args.pressure:
        parser.error("--reserve requires --pressure")
    if not args.shared and not args.reserve and 224 in (args.pressure or []):
        parser.error("use --reserve with 224")
    if args.pressure and (args.far or args.case):
        parser.error("--pressure has separate full, packed and planned builds")
    cases = args.case or CASES
    modes = VARIANTS + ("far",) if args.far else VARIANTS
    os.umask(0o077)
    dest = ROOT / "results/screenshots" / f"restore-{secrets.token_hex(4)}"
    dest.mkdir(parents=True)
    print(dest, flush=True)
    if args.pressure or args.cycle or args.spans or args.early:
        spans = args.early or args.spans or args.cycle in ("spans", "demo-spans", "early")
        features = ["--features", "span-five" if args.compare_runs else "spans"] if spans else []
        subprocess.run(["cargo", "build", "--locked", "--quiet", "--release", "--manifest-path",
                        "engine/Cargo.toml", "--example", "mesh_pressure", *features], check=True, cwd=ROOT)
        if args.early:
            run_early(dest, args.still, args.turn, args.scatter, args.compare_words, args.compare_runs)
            return
        if args.spans:
            run_spans(dest, args.still, args.turn, args.scatter, args.equal_cull, args.midpoint)
            return
        if args.cycle:
            run_cycle(args.cycle, dest)
            return
        for n in args.pressure:
            with TemporaryDirectory(dir=LOCAL) as tmp:
                path = Path(tmp) / "initial.fcs"
                rows = subprocess.check_output([ROOT / "engine/target/release/examples/mesh_pressure",
                                                path, str(n), *(["--shared"] if args.shared else
                                                               ["--reserve"] if args.reserve else []), *(["--vary"] if args.vary else [])],
                                               text=True, cwd=ROOT)
                reference = [list(map(int, row.split())) for row in rows.splitlines()]
                source = path.read_bytes()
            if args.shared:
                plain, shared = reference
                if args.vary or n <= 192:
                    if plain != shared or shared[6:] != [0, 0]:
                        raise ValueError("mismatched or low-pressure layers must stay private")
                elif (plain[6:] != [0, 0] or shared[0:2] != [169, 0] or shared[5] < plain[5]
                      or shared[6] < 2 or shared[2] >= plain[2]):
                    raise ValueError("expected all chunks, no lost faces and reduced dense capacity")
                trial = "layers" if args.turn else "still" if args.still else None
                if args.windowed:
                    before = run(f"dense{n}", "shared", dest, source, shared, trial)
                    after = run(f"dense{n}", "windowed", dest, source, shared, trial)
                    if before[:3] != after[:3] or (args.still and before != after):
                        raise ValueError("different fixed view from the same shared meshes")
                    if args.turn:
                        compare_endpoints(f"dense{n}", dest, source, {"shared": shared, "windowed": shared})
                else:
                    before = run(f"dense{n}", "reserve", dest, source, plain[:6], trial)
                    after = run(f"dense{n}", "shared", dest, source, shared, trial)
                print(n, "slots, shared bytes", *shared[6:], "different PNGs",
                      sum(a != b for a, b in zip(before, after)), flush=True)
                if (args.vary or not plain[1]) and before != after:
                    raise ValueError("shared layers changed a complete island")
                continue
            if args.reserve:
                planned, reserve = reference
                if ((reserve[1] > 0) != (n == 224) or (planned[1] > 0) != (n >= 192)
                        or (n >= 192 and reserve[1] >= planned[1])):
                    raise ValueError("unexpected PC reserve coverage")
                if args.turn:
                    before = run(f"dense{n}", "repeat", dest, source, reserve, play="retry")
                    after = run(f"dense{n}", "reserve", dest, source, reserve, play="retry")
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
