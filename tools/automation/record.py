"""Encode original PSP frames from an isolated PPSSPP run. Requires optional FFmpeg."""
import argparse
import json
import os
from pathlib import Path
import secrets
import shutil
import subprocess
from tempfile import TemporaryDirectory

from metrics import BEND_TRACES, FARM_RENDERERS, SAVE_TRIALS, TOWER_VIEWS, check_trial_reference, current_metrics, farm_metrics, check_tower_reference, cutter_metrics, postwait_metrics, tower_metrics, unload_metrics
from run_benchmark import BANK_TRIALS, CUTTER_TRIALS, FLIGHTS, LIGHTING, LOCAL, ROOT, SEAM_MODES, TERRAIN_PROFILES, TOWER_TRIALS, verify


DEPOTS = ("depot", "shuttle")
YARDS = {"items96": 96, "items192": 192, "mixed192": 192}


def current_movie(log, run, reference, view="current"):
    player, = [s.split()[3:] for s in log.splitlines() if s.startswith(f"PV {run} PLAYER ")]
    data, = [s.split()[3:] for s in log.splitlines() if s.startswith(f"PV {run} CURRENT ")]
    fields = ("ticks", "player_x", "player_y", "player_z", "paused", "impacts")
    row = dict(zip(fields, map(int, player), strict=True))
    row.update(current_metrics(data, row, view))
    if row["drift_ticks"] != 240:
        raise ValueError("incomplete channel movie")
    check_trial_reference(row, reference)
    return row


def tower_movie(log, run, reference, view="tower"):
    records = [line.split()[3:] for line in log.splitlines() if line.startswith(f"PV {run} TOWER ")]
    if len(records) != 1:
        raise ValueError("missing or duplicate tower record")
    row = tower_metrics(records[0], view=view)
    if row["tower_ticks"] != 240:
        raise ValueError("incomplete tower movie")
    row["ticks"] = row["tower_end"]
    check_tower_reference(row, reference)
    return row


def unload_rock(frame):
    """Read the central basalt and its shadow, excluding padding and alpha."""
    def mean(x, y, w, h, channel):
        return sum(frame[4*(512*j+i)+channel] for j in range(y, y+h) for i in range(x, x+w)) / (w*h)

    # At this fixed camera the rock is purple and the floor shadow dark.
    # With no rock, both surfaces are neutral and the floor is brighter.
    if len(frame) != 512*272*4:
        raise ValueError("incomplete unload frame")
    green = mean(183, 86, 10, 3, 1)
    blue = mean(183, 86, 10, 3, 2)
    shadow = mean(167, 199, 8, 5, 1)
    if blue-green > 20 and 35 < shadow < 70:
        return 12
    if abs(blue-green) < 15 and 70 < shadow < 115:
        return 0
    raise ValueError("unreadable basalt or inconsistent shadow")


def unload_frames(raw, reference):
    """Measure the delay from a simulated block change to the first matching frame."""
    samples = [line.split()[1:] for line in reference.splitlines() if line.startswith("BASALT ")]
    if len(samples) != 120 or any(len(row) != 2 or int(row[0]) != 2*(i+1) or row[1] not in ("0", "12")
                                  for i, row in enumerate(samples)):
        raise ValueError("missing basalt reference")
    with raw.open("rb") as source:
        shown = [unload_rock(source.read(512*272*4)) for _ in samples]
        if source.read(1):
            raise ValueError("unexpected extra unload frame")
    return unload_lag([int(row[1]) for row in samples], shown)


def unload_lag(expected, shown):
    if len(expected) != len(shown) or set(expected) != {0, 12} or shown[0] != expected[0]:
        raise ValueError("different initial rock or no production")
    changed = stale = longest = run = 0
    for i, (block, image) in enumerate(zip(expected, shown)):
        changed += int(i > 0 and block != expected[i-1])
        if image != block:
            run += 1
            longest = max(run, longest)
            stale += 1
        else:
            run = 0
    return dict(rock_changes=changed, stale_frames=stale, longest_stale_frames=longest,
                final_image_matches=shown[-1] == expected[-1])


def cutter_images(raw, tower, frames):
    """Check the three visible machines independently of their delivery totals."""
    # These rectangles enclose the three rock faces and their shadows in the
    # fixed seed-7 camera. Ignore PSP framebuffer alpha and the 32 padded columns.
    boxes = ((96, 120), (226, 246), (355, 382))
    changes = [0] * 3
    previous = [None] * 3
    states = [set() for _ in boxes]
    size = 512 * 272 * 4
    with raw.open("rb") as source:
        for _ in range(frames):
            frame = source.read(size)
            if len(frame) != size:
                raise ValueError("incomplete cutter frame")
            for i, (left, right) in enumerate(boxes):
                tile = b"".join(frame[(512*y + left)*4:(512*y + right)*4] for y in range(138, 165))
                rgb = (tile[0::4], tile[1::4], tile[2::4])
                changes[i] += int(previous[i] is not None and previous[i] != rgb)
                previous[i] = rgb
                states[i].add(rgb)
        if source.read(1):
            raise ValueError("unexpected extra cutter frame")
    for i, count in enumerate(changes):
        # The first visible image can predate the first mesh publication.
        switches = tower[f"cutter_{i}_switches"]
        if len(states[i]) > 2 or count not in (switches, switches + 1):
            raise ValueError(f"cutter {i} pixels disagree with mesh deliveries")
    return changes


def terrain_metrics(log, profile):
    """Check the sizes actually resident in the movie renderer."""
    rows = [line.split()[2:] for line in log.splitlines() if line.startswith("FC MOVIE ")]
    if len(rows) != 1 or len(rows[0]) != 6:
        raise ValueError("missing or duplicate terrain record")
    radius, slots, far, patches, peak, final = map(int, rows[0])
    if ((radius, far) != TERRAIN_PROFILES[profile] or slots != (radius*2+1)**2
            or patches != (2*(far//64+1)+1)**2 or not 0 <= final <= peak <= slots):
        raise ValueError("movie terrain does not match the selected profile")
    return dict(terrain=profile, detail_radius=radius, slots=slots, far_m=far, patches=patches,
                peak_fallback=peak, final_fallback=final)


def coverage_metrics(log, terrain, budget_ms):
    """Track missing detail by world position, including right-censored runs."""
    if budget_ms not in (2, 4, 6, 8, 14):
        raise ValueError("unexpected terrain budget")
    rows = [line.split()[2:] for line in log.splitlines() if line.startswith("FC COVER ")]
    frames, radius = terrain["frames"], terrain["detail_radius"]
    side = radius * 2 + 1
    rate = terrain["capture_hz"]
    if not frames or len(rows) != frames or rate not in (30, 60):
        raise ValueError("missing coverage samples")
    intervals, samples, active = [], [], {}
    streak = longest = 0
    center_missing = 0

    def close(key, end, reason):
        first = active.pop(key)
        intervals.append(dict(chunk=list(key), start=first, end=end, frames=end-first, reason=reason))

    for frame, row in enumerate(rows):
        if len(row) != 7 + side:
            raise ValueError("wrong coverage row length")
        index, tick, x, z, pending, fallback, budget = map(int, row[:7])
        masks = [int(value, 16) for value in row[7:]]
        if (index != frame or tick != (60 // rate) * (frame + 1) or budget != budget_ms
                or not 0 <= pending <= side * side or any(not 0 <= m < 1 << side for m in masks)):
            raise ValueError(f"invalid coverage sample at frame {frame}")
        missing = {(x - radius + dx, z - radius + dz)
                   for dz, mask in enumerate(masks) for dx in range(side) if mask & (1 << dx)}
        if len(missing) != fallback:
            raise ValueError(f"coverage differs from horizon at frame {frame}")
        for key in sorted(active.keys() - missing):
            inside = abs(key[0] - x) <= radius and abs(key[1] - z) <= radius
            close(key, frame, "resident" if inside else "evicted")
        for key in missing:
            active.setdefault(key, frame)
        center_missing += (x, z) in missing
        streak = streak + 1 if missing else 0
        longest = max(longest, streak)
        samples.append(dict(frame=frame, tick=tick, center=[x, z], pending=pending, fallback=fallback))
    for key in sorted(active):
        close(key, frames, "end")
    counts = [s["fallback"] for s in samples]
    if sum(r["frames"] for r in intervals) != sum(counts):
        raise ValueError("coverage intervals do not match per-frame totals")
    if (max(counts), counts[-1]) != (terrain["peak_fallback"], terrain["final_fallback"]):
        raise ValueError("coverage differs from movie summary")
    return dict(frames=frames, capture_hz=rate, budget_ms=budget_ms, detail_radius=radius,
                frames_with_fallback=sum(bool(n) for n in counts), longest_run=longest,
                peak_pending=max(s["pending"] for s in samples), center_missing=center_missing,
                chunk_frames=sum(counts), longest_chunk_run=max((r["frames"] for r in intervals), default=0),
                samples=samples, intervals=intervals)


def herd_metrics(log, count, frames, renderer, yard=False):
    """Measure CPU submission separately from emulation and video I/O."""
    tag = "FC YARD " if yard else "FC HERD "
    rows = [list(map(int, line.split()[2:])) for line in log.splitlines()
            if line.startswith(tag)]
    if len(rows) != frames or not frames:
        raise ValueError("missing actor diagnostics")
    for i, (tick, bodies, submitted, us, added, end, dirty) in enumerate(rows, 1):
        if (tick != 2 * i or bodies != count or not 0 < submitted <= bodies
                or us <= 0 or not 0 < added <= end < 128 * 1024 or not 0 <= dirty <= submitted):
            raise ValueError(f"invalid actor diagnostics at frame {i}")
        if renderer != "stable" and submitted < bodies:
            raise ValueError(f"missing actor at frame {i}")
        cached = renderer in ("herd", "singles", "parcels")
        if (not cached and not yard and dirty) or (cached and i == 1 and dirty != bodies):
            raise ValueError(f"unexpected vertex updates at frame {i}")
    _, _, shown, times, costs, ends, changes = zip(*rows)
    return dict(renderer=renderer, frames=frames, bodies=count, min_submitted=min(shown),
                peak_display_list_bytes=max(ends), max_actor_bytes=max(costs),
                updates=sum(changes), mean_submit_us=sum(times)/frames,
                worst_submit_us=max(times), first_submit_us=times[0],
                worst_after_first_us=max(times[1:], default=0))


def depot_metrics(log, frames, renderer):
    """Check the transfer and retain per-frame geometry for comparisons."""
    samples = [list(map(int, line.split()[2:])) for line in log.splitlines()
               if line.startswith("FC DEPOT ")]
    if len(samples) != frames or frames < 72:
        raise ValueError("missing freight delivery")
    for i, (tick, total, source, dest, faces, calls, size, us) in enumerate(samples, 1):
        if (tick != i * 2 or total != 32 or source != (32 if tick < 6 else 0)
                or dest != (32 if tick >= 144 else 0) or min(faces, calls, size, us) <= 0
                or size >= 128 * 1024):
            raise ValueError(f"invalid freight or drawing counters at frame {i}")
    return dict(renderer=renderer, frames=frames, delivered=samples[-1][3],
                mean_submit_us=sum(row[-1] for row in samples) / frames,
                peak_list_bytes=max(row[-2] for row in samples),
                geometry=[row[4:7] for row in samples])


def cart_metrics(log, frames, renderer):
    """Check the observed cart path in units of 1/1024 m in both directions."""
    samples = [list(map(int, line.split()[2:])) for line in log.splitlines()
               if line.startswith("FC CART ")]
    if len(samples) != frames or frames < 72:
        raise ValueError("missing cart frames")
    smooth = renderer == "carts"
    last = 2
    previous = 2048
    start = 0
    origin = 2
    peak = fractional = 0
    for i, (tick, cell, x, us) in enumerate(samples, 1):
        if (tick != i * 2 or us <= 0 or not 2 <= cell <= 14
                or (tick <= 144 and cell != min(14, 2 + (tick + 6) // 12))):
            raise ValueError(f"invalid cart at frame {i}")
        if cell != last:
            if tick % 6 or abs(cell - last) != 1:
                raise ValueError(f"skipped rail at frame {i}")
            start, origin, last = tick, last, cell
        duration = 6 if cell in (2, 14) else 12
        remaining = max(0, duration - (tick - start)) if smooth else 0
        expected = round(1024 * (cell + (origin - cell) * remaining / duration))
        if x != expected or abs(x - previous) > (342 if smooth else 1024):
            raise ValueError(f"wrong cart position at frame {i}")
        peak = max(peak, abs(x - previous))
        fractional += int(x % 1024 != 0)
        previous = x
    return dict(max_step_1024=peak, fractional_frames=fractional,
                mean_actor_us=sum(row[-1] for row in samples) / frames,
                peak_actor_us=max(row[-1] for row in samples))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("route", choices=(*FLIGHTS, *SAVE_TRIALS, "archive", "workshop", "relamp", "walk", "build", "geology", "underground", "rail", "railstep", *DEPOTS, "herd12", "herd24", "herd48", *YARDS))
    parser.add_argument("--duration", type=int, choices=range(1, 31), default=6)
    parser.add_argument("--seed", type=int, default=7)
    parser.add_argument("--terrain", choices=TERRAIN_PROFILES, default="balanced")
    parser.add_argument("--clip", choices=("standard", "ge", "overlap"), default="standard",
                        help="PPSSPP experiment for the near clipping correction")
    parser.add_argument("--renderer", choices=("stable", *TOWER_TRIALS, *LIGHTING, "carts", "ranges", "words", "offsets", "formats", "equipment", "colors", "inlays", "animals", "herd", "singles", "parcels", "paced", "staged", "ahead", "projected", "sphere", "lattice", "rim", "border", "tileedges", "gridfar", *SEAM_MODES, "aged", "aged-ring", "carry", "postwait", "postwait30", "guard", "water", "predict", "origin", "batch", "masks", "buried", "slices", "adaptive", "adaptive-15", "seams", "occlusion", "crop", "window", "slabs", "sections", "balanced"), default="stable")
    parser.add_argument("--keep-source", action="store_true", help="retain uncompressed frames for comparison")
    parser.add_argument("--coverage", action="store_true", help="track missing detail chunks during flight or the bend descent")
    parser.add_argument("--per-tick", action="store_true", help="record every simulation tick with --coverage")
    parser.add_argument("--budget-ms", type=int, choices=(2, 4, 6, 8, 14),
                        default=os.environ.get("FC_BUDGET", "14"), help="terrain preparation target per frame")
    args = parser.parse_args()
    if args.renderer in TOWER_TRIALS and args.route not in TOWER_VIEWS:
        parser.error("select the tower recording for tower renderers")
    if args.renderer == "adaptive-15" and (args.route != "bend" or not args.coverage or args.budget_ms != 14):
        parser.error("adaptive-15 requires bend coverage with the 14 ms ceiling")
    diagnostic = ((args.route in ("current", "bend", "tower-deck", "tower-farm") and args.renderer == "window")
                  or (args.route == "bend" and args.coverage and args.renderer in BEND_TRACES))
    if args.route in SAVE_TRIALS and ((args.renderer not in ("stable", *TOWER_TRIALS) and not diagnostic)
                                  or args.duration != 4 or args.seed != 7 or args.clip != "standard"
                                  or args.terrain != "balanced"
                                  or (args.budget_ms != 14 and not (args.route == "bend" and args.coverage))):
        parser.error("tower requires --duration 4, Balanced, seed 7 and standard clipping")
    if args.duration > 15 and args.route not in FLIGHTS:
        parser.error("only flight recordings can exceed 15 seconds")
    if args.per_tick and not args.coverage:
        parser.error("per-tick recording requires coverage")
    if args.route == "tower-farm" and args.renderer not in FARM_RENDERERS:
        parser.error("unsupported farm renderer")
    if args.route in ("current", "bend", "tower-deck") and args.renderer != "stable" and not diagnostic:
        parser.error("unsupported channel or deck movie")
    if (args.route == "tower-water" and args.renderer not in ("sky-cycle", "sky-shallows")
            or args.renderer == "sky-shallows" and args.route != "tower-water"):
        parser.error("select the water channel with sky-cycle or sky-shallows")
    if (args.route == "tower-lines" and args.renderer not in CUTTER_TRIALS
            or args.renderer in BANK_TRIALS and args.route != "tower-lines"):
        parser.error("select a matching tower-lines renderer")
    rate = 15 if args.route == "tower-lines" else 60 if args.per_tick else 30
    if args.renderer in ("aged", "aged-ring", "carry") and args.route not in FLIGHTS:
        parser.error("queue experiments require a flight")
    if args.renderer == "postwait30" and args.terrain != "quality":
        parser.error("postwait30 is a Quality-only experiment")
    if args.renderer in ("postwait", "postwait30") and (args.route not in FLIGHTS or args.budget_ms != 14):
        parser.error("postwait requires a flight and 14 ms")
    if args.coverage and (
            args.route not in (*FLIGHTS, "bend") or args.renderer in ("paced", "staged", "ahead")):
        parser.error("coverage requires a flight or bend without list replay")
    if args.budget_ms != 14 and args.renderer in ("paced", "staged", "ahead"):
        parser.error("list replay requires the default terrain budget")
    radius, far = TERRAIN_PROFILES[args.terrain]
    if args.terrain != "balanced" and (args.route not in (*FLIGHTS, "walk", "build")
                                       or args.renderer in ("paced", "staged", "ahead")):
        parser.error("terrain profiles require a flight, walk or build without list replay")
    if args.route in ("workshop", "relamp") and args.renderer not in ("stable", *LIGHTING):
        parser.error("choose a lighting renderer for the workshop")
    if args.renderer in LIGHTING and args.route not in ("workshop", "relamp"):
        parser.error("select the workshop for lamp columns")
    if args.route == "archive" and args.renderer not in ("stable", "ranges", "words"):
        parser.error("use stable, ranges or words to replay the archive build")
    if args.renderer in ("ranges", "words") and args.route != "archive":
        parser.error("select the archive build for the range comparison")
    if args.renderer == "carts" and args.route not in DEPOTS:
        parser.error("select the depot for the cart comparison")
    if args.route in DEPOTS and (args.duration < 3 or args.renderer not in ("stable", "colors", "inlays", "equipment", "carts")):
        parser.error("use stable, colors, inlays, equipment or carts for at least 3 seconds at the depot")
    if args.route in YARDS and args.renderer not in ("stable", "singles", "parcels"):
        parser.error("use stable, singles or parcels for the item yard")
    if args.route not in YARDS and args.renderer in ("singles", "parcels"):
        parser.error("select an item yard for these renderers")
    if args.route.startswith("herd") and args.renderer not in ("stable", "animals", "herd"):
        parser.error("use stable, animals or herd for the animal comparison")
    if args.renderer in ("animals", "herd") and args.route not in ("herd12", "herd24", "herd48"):
        parser.error("the animal mesh comparison requires a herd recording")
    if args.route not in FLIGHTS and args.renderer in ("paced", "staged", "ahead"):
        parser.error("streaming list recordings require a flight")
    if (args.route.startswith("herd") or args.route in YARDS) and args.duration >= 10:
        parser.error("the fixed population trial ends before natural spawning at 10 seconds")
    movie = "glide.mp4" if args.route in FLIGHTS else f"{args.route}.mp4"
    ffmpeg = shutil.which("ffmpeg")
    if not ffmpeg:
        parser.error("add FFmpeg to PATH to record a video")
    os.umask(0o077)
    clip = "" if args.clip == "standard" else f"-{args.clip}"
    terrain = "" if args.terrain == "balanced" else f"-{args.terrain}"
    dest = ROOT / "results/videos" / f"{args.route}-{args.renderer}{clip}{terrain}-{secrets.token_hex(4)}"
    dest.mkdir(parents=True)
    print(dest, flush=True)
    folder = ROOT / "build/movie"
    run = secrets.token_hex(8)
    with (dest / "build.log").open("wb") as log:
        subprocess.run([ROOT / "tools/setup/build.sh", "rust", "ppsspp", str(args.duration)],
                       env=dict(os.environ, PV_RUN=run, FC_MODE=args.route, FC_CLIP=args.clip, FC_RENDER=args.renderer,
                                FC_VIEW=args.route if args.route in SAVE_TRIALS else "full",
                                FC_COVERAGE=str(int(args.coverage)), FC_PER_TICK=str(int(args.per_tick)),
                                FC_BUDGET=str(args.budget_ms),
                                FC_RADIUS=str(radius), FC_FAR=str(far), FC_SCENE="movie", FC_SEED=str(args.seed)),
                       stdout=log, stderr=subprocess.STDOUT, check=True)
    verify(folder, "farcraft-psp.prx")
    with TemporaryDirectory(dir=LOCAL) as tmp, (dest / "run.log").open("wb") as log:
        subprocess.run([LOCAL / "squashfs-root/bin/PPSSPPHeadless", "--graphics=software",
                        f"--memstick={tmp}", folder / "EBOOT.PBP"], env=dict(os.environ, HOME=tmp),
                       cwd=tmp, stdout=log, stderr=subprocess.STDOUT, timeout=60+30*args.duration, check=True)
        raw = Path(tmp) / "FCFRAMES.RAW"
        if raw.stat().st_size != 512*272*4*rate*args.duration:
            raise ValueError("incomplete recording")
        raw_log = (dest / "run.log").read_text(errors="replace")
        metrics = terrain_metrics(raw_log, args.terrain)
        metrics.update(route=args.route, renderer=args.renderer, seed=args.seed, frames=args.duration * rate,
                       capture_hz=rate, clip=args.clip, budget_ms=args.budget_ms)
        if args.route in ("current", "bend"):
            reference = ROOT / "build/tower" / (run + ".fcs.txt")
            metrics["current"] = current_movie(raw_log, run, reference.read_text(), args.route)
        if args.route in TOWER_VIEWS:
            reference = ROOT / "build/tower" / (run + ".fcs.txt")
            metrics["tower"] = tower_movie(raw_log, run, reference.read_text(), args.route)
            if args.route == "tower-farm":
                counts, = [s.split()[3:] for s in raw_log.splitlines() if s.startswith(f"PV {run} FARM ")]
                metrics["tower"].update(farm_metrics(counts, metrics["tower"]))
            if args.route == "tower-unload":
                counts, = [s.split()[3:] for s in raw_log.splitlines() if s.startswith(f"PV {run} UNLOAD ")]
                metrics["tower"].update(unload_metrics(counts, metrics["tower"]["basalt"]))
                metrics["unload_display"] = unload_frames(raw, reference.read_text())
            if args.route == "tower-lines":
                (counts,) = [line.split()[3:] for line in raw_log.splitlines()
                             if line.startswith(f"PV {run} CUTTERS ")]
                metrics["tower"].update(cutter_metrics(counts, metrics["frames"],
                                                       batch=args.renderer in ("sky-batch", "sky-rims", "sky-initial")))
                metrics["cutter_image_changes"] = cutter_images(raw, metrics["tower"], metrics["frames"])
                if args.renderer != "sky-window" and min(metrics["cutter_image_changes"]) < 2:
                    raise ValueError("a stone cutter never completed a visible cycle")
        if args.renderer in ("postwait", "postwait30"):
            metrics.update(postwait_metrics(raw_log, metrics["frames"]))
        if args.coverage:
            summary = coverage_metrics(raw_log, metrics, args.budget_ms)
            (dest / "coverage.json").write_text(json.dumps(summary, indent=2) + "\n")
        (dest / "terrain.json").write_text(json.dumps(metrics, indent=2) + "\n")
        if args.keep_source:
            shutil.copyfile(raw, dest / "frames.rgba")
        subprocess.run([ffmpeg, "-v", "error", "-n", "-f", "rawvideo", "-pixel_format", "rgba",
                        "-video_size", "512x272", "-framerate", str(rate), "-i", raw, "-vf", "crop=480:272:0:0",
                        "-an", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "16", "-movflags",
                        "+faststart", dest / movie], check=True)

    if args.route in DEPOTS:
        log = (dest / "run.log").read_text(errors="replace")
        summary = depot_metrics(log, args.duration * 30, args.renderer)
        summary.update(cart_metrics(log, args.duration * 30, args.renderer))
        (dest / "depot.json").write_text(json.dumps(summary) + "\n")
    if args.route.startswith("herd") or args.route in YARDS:
        log = (dest / "run.log").read_text(errors="replace")
        yard = args.route in YARDS
        count = YARDS[args.route] if yard else int(args.route[4:])
        summary = herd_metrics(log, count, 30 * args.duration, args.renderer, yard)
        name = "items.json" if yard else "animals.json"
        (dest / name).write_text(json.dumps(summary, indent=2) + "\n")


if __name__ == "__main__":
    main()
