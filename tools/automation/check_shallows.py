"""Compare shallow water and currents in isolated PPSSPP play builds."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import secrets
import subprocess
import zipfile
from tempfile import TemporaryDirectory

from play_timing import parse_play, summary
from run_benchmark import LOCAL, ROOT, verify

PROBE = ROOT / "engine/target/release/examples/shallows"
KEYS = ("2.8:8:0.1,3.1:64:0.1,3.4:64:0.1,3.7:64:0.1,4:64:0.1,"
        "4.3:32:0.1,4.6:16384:0.1,4.9:16384:0.1,8.4:8:0.1,"
        "9.4:8192:0.4,10.6:32768:0.4,13:8:0.1,13.3:64:0.1,13.6:64:0.1,13.9:64:0.1,"
        "14.2:16384:0.1,14.8:8:0.1,15.1:8:0.1,15.4:16:0.1,15.7:16384:0.1")


def turn_inputs(rows, *, refill=False, spring=False):
    # Each advance samples one pad for all fixed ticks since the last frame.
    # The first interval is omitted by the clock trace while the camera rests.
    keys = bytearray()
    initial_tick = 90 if refill or spring else 0
    mapping = {256: 3, 512: 4} if refill else {8192: 1, 32768: 2}
    if spring:
        mapping = {256: 3}
    mapping.update({0: 0, 8: 0})
    for row in rows:
        n = row["tick"] - initial_tick - len(keys)
        key = mapping.get(row["buttons"])
        if not 0 <= n <= 6 or key is None:
            raise ValueError("unexpected pad or missed tick")
        keys.extend([key] * n)
    if not 260 <= len(keys) <= 290:
        raise ValueError("unexpected simulation duration")
    if spring:
        for half, expected in ((keys[:110], 51), (keys[110:], 55)):
            n = half.count(3)
            if not 27 <= n <= 33 or abs(half.index(3)-expected) > 4 or bytes([3])*n not in half:
                raise ValueError("expected two separate mining holds")
        return keys
    actions = ((3, 51, 30), (4, 165, 6)) if refill else ((1, 60, 24), (2, 132, 24))
    for button, start, duration in actions:
        n = keys.count(button)
        if (abs(n - duration) > 3 or abs(keys.index(button) - start) > 4
                or bytes([button])*n not in keys):
            raise ValueError("unexpected pad timing")
    return keys


CHANNELS = ("east", "west", "drift")


def capture(root, place, radius, *, ripples=False, grade=False, renew=False, pack=None, tiles=None, falls=False):
    name = f"shallows-{radius}" if radius else "stable"
    folder = ROOT / f"build/timing-ppsspp-{name}"
    wade = place == "wade"
    if wade:
        folder = folder.with_name(folder.name + "-wade")
    bank = place in ("east", "west", "elbow", "cascade")
    drift = place in ("drift", "bend")
    refill = place == "refill"
    spring = place == "spring"
    probe = LOCAL / "renew-check/release/examples/shallows" if renew else PROBE
    if ripples:
        folder = folder.with_name(folder.name + "-ripples")
    if grade:
        folder = folder.with_name(folder.name + "-grade")
    if falls:
        folder = folder.with_name(folder.name + "-falls")
    if renew:
        folder = folder.with_name(folder.name + "-renew")
    if tiles is not None:
        folder = folder.with_name(folder.name + "-tiles")
    out = root / (f"{place}-{radius}" + ("-ripples" if ripples else ""))
    if grade:
        out = out.with_name(out.name + "-grade")
    if falls:
        out = out.with_name(out.name + "-falls")
    if renew:
        out = out.with_name(out.name + "-renew")
    out.mkdir()
    verify(folder, "farcraft-psp.prx")
    with TemporaryDirectory(dir=LOCAL) as tmp:
        mem = Path(tmp)
        saves = mem / "PSP/FARCRAFT_PREVIEW"
        saves.mkdir(parents=True)
        slot = 1 if pack is None or refill else CHANNELS.index(place)
        initial, result = (saves / (slots[slot] + ".FCS") for slots in ("ACE", "BDF"))
        if pack is None:
            subprocess.run([probe, place, initial], check=True)
        else:
            for filename, data in pack.items():
                (saves / filename).write_bytes(data)
        resource = saves / "TERRAIN.FCT"
        if tiles is not None and tiles[1] is not None:
            resource.write_bytes(tiles[1])
        source = initial.read_bytes()
        pbp = mem / "EBOOT.PBP"
        pbp.write_bytes((folder / "EBOOT.PBP").read_bytes())
        print(place, name, hashlib.sha256(pbp.read_bytes()).hexdigest(), flush=True)
        controls = KEYS.replace("9.4:8192:0.4,10.6:32768:0.4,", "") if wade or bank or drift else KEYS
        if refill:
            controls = KEYS.replace("9.4:8192:0.4,10.6:32768:0.4,", "9.25:256:0.5,11.15:512:0.1,")
        if spring:
            controls = KEYS.replace("9.4:8192:0.4,10.6:32768:0.4,", "9.25:256:0.5,11.15:256:0.5,")
        if slot != 1:
            controls = controls.replace("4.3:32:0.1,", "4.3:128:0.1," if slot else "")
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
        markers = [line for line in log.splitlines() if line.startswith("FC TILES ")]
        if markers != ([] if tiles is None else ["FC TILES " + tiles[0]]):
            raise ValueError("unexpected local tile status")
        if tiles is not None and (resource.read_bytes() if resource.exists() else None) != tiles[1]:
            raise ValueError("the game wrote to the terrain pack")
        if log.splitlines().count("FC RIPPLES") != int(ripples):
            raise ValueError("unexpected water animation build")
        if log.splitlines().count("FC GRADE") != int(grade):
            raise ValueError("unexpected waterline build")
        if log.splitlines().count("FC FALLS") != int(falls):
            raise ValueError("unexpected waterfall build")
        if log.splitlines().count("FC RENEW") != int(renew):
            raise ValueError("wrong source renewal mode")
        if log.splitlines().count("FC WADE") != int(wade):
            raise ValueError("wrong analog playback build")
        if "FC EXIT" not in log or initial.read_bytes() != source:
            raise RuntimeError("unclean game exit or changed source save")
        if pack is not None:
            actual = {f.name: f.read_bytes() for f in saves.glob("*.FCS") if f != result}
            if actual != pack:
                raise ValueError("another channel save was modified")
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
        keys = bytearray() if wade or bank or drift else turn_inputs(rows, refill=refill, spring=spring)
        inputs = mem / "turns.bin"
        inputs.write_bytes(keys)
        print(stats, keys.count(1), keys.count(2), flush=True)
        subprocess.run([probe, place, initial, result, inputs], check=True)
        stats.update(water_bytes=allocated, radius=radius, place=place,
                     sha256=hashlib.sha256(pbp.read_bytes()).hexdigest())
        (out / "metrics.json").write_text(json.dumps(stats, indent=2) + "\n")
        # Matching input ticks alone would not establish an identical camera.
        poses = [(r["tick"], r["chunk_x"], r["chunk_z"], r["x_bits"], r["y_bits"],
                  r["z_bits"], r["yaw_bits"], r["pitch_bits"]) for r in rows]
        if bank and (not poses or len({p[1:] for p in poses}) != 1
                     or any(r["buttons"] not in (0, 8) for r in rows)):
            raise ValueError("the camera moved on the observation platform")
        if (refill or spring) and len({p[1:] for p in poses}) != 1:
            raise ValueError("the camera moved while collecting or replacing the source")
        if wade or drift:
            expected = [tuple(map(int, line.split())) for line in inputs.read_text().splitlines()]
            first = 91 if drift else 1
            if not poses or poses[-1][0] != first + len(expected)-1 or any(
                    not first <= t[0] < first+len(expected) or t != expected[t[0]-first] for t in poses):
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


def bank_frames(folder, pattern="%03d.png"):
    raw = subprocess.check_output([
        "ffmpeg", "-v", "error", "-i", folder / pattern, "-vf", "crop=480:272:0:0",
        "-pix_fmt", "rgb24", "-f", "rawvideo", "-"
    ], timeout=30)
    size = 480 * 272 * 3
    if len(raw) != size * 80:
        raise ValueError("missing bank image")
    return [raw[i:i+size] for i in range(0, len(raw), size)]


def bank_shift(frames):
    # Correlate green-channel changes 100 ms apart. Subtracting adjacent
    # frames suppresses the stationary bed. Avoid the crosshair and ends.
    area = [(480*y+x)*3+1 for y in range(120, 160, 4)
            for x in range(105, 375, 3) if abs(x-240) > 15]

    def correlation(a, b, c, d, offset):
        return sum((b[i]-a[i]) * (d[i+offset]-c[i+offset]) for i in area)

    scores = {dx: sum(correlation(*frames[t:t+4], dx*3) for t in range(0, 80, 4))
              for dx in range(-14, 15)}
    peak = max(scores, key=scores.get)
    if scores[peak] <= 0 or scores[peak] <= 2 * max(v for dx, v in scores.items() if dx * peak <= 0):
        raise ValueError("ambiguous current direction")
    return peak


def compare_bank(control, animated, direction):
    still = bank_frames(control)
    frames = bank_frames(animated)
    if len(set(still)) != 1 or len(set(frames)) < 48:
        raise ValueError("moving control or frozen stream")
    # The same colour and geometry must survive outside the channel.
    for frame in frames:
        for band in (slice(None, 116*1440), slice(188*1440, None)):
            if frame[band] != still[0][band]:
                raise ValueError("moving bank or HUD")
    shift = bank_shift(frames)
    if not 7 <= (shift if direction == "east" else -shift) <= 11:
        raise ValueError("texture moved against the current or at the wrong speed")
    print(direction, "shift over 100 ms", shift, "distinct images", len(set(frames)), flush=True)


def bank_movie(root):
    inputs = []
    for name in ("west", "east"):
        inputs += ["-framerate", "20", "-i", root / f"{name}-4-ripples" / "%03d.png"]
    filters = ("[0:v]crop=480:272:0:0,split=2[a][x];[1:v]crop=480:272:0:0,split=2[b][y];"
               "[a][b]hstack[top];[x]crop=240:72:120:116,scale=480:144:flags=neighbor[left];"
               "[y]crop=240:72:120:116,scale=480:144:flags=neighbor[right];"
               "[left][right]hstack[bottom];[top][bottom]vstack")
    subprocess.run(["ffmpeg", "-v", "error", "-n", *inputs, "-filter_complex", filters,
                    "-an", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "13",
                    "-movflags", "+faststart", root / "ripples.mp4"], check=True, timeout=60)


def check_drift_wall(frames, *, sloped=False):
    # Through a missing bank the forest below the channel creates fine
    # contrast. The wall itself and the water have only broad edges.
    if len(frames) != 80 or any(len(f) != 480 * 272 * 3 for f in frames):
        raise ValueError("incomplete drift capture")
    # The exposed timber fills the narrow strip late in the sloped
    # run. Widen it to include the moving water/wood boundary.
    start = 302 if sloped else 364
    strip = [(480*y+x)*3+1 for y in range(176, 226) for x in range(start, 386)]
    counts = [sum(abs(f[i]-f[i+3]) >= 8 for i in strip) for f in frames]
    low, high = (80, 350) if sloped else (10, 180)
    if min(counts) < low or max(counts) > high:
        raise ValueError(f"missing or blank right bank: {min(counts)}..{max(counts)}")
    return min(counts), max(counts)


def check_drift(root, pack=None):
    a = capture(root, "drift", 4, pack=pack)
    b = capture(root, "drift", 4, ripples=True, pack=pack)
    if (a[0] != b[0] or len(set(a[3]) & set(b[3])) < 180
            or abs(a[3][-1][0] - b[3][-1][0]) > 1
            or a[3][-1][0] == b[3][-1][0] and a[1] != b[1]):
        raise ValueError("drift timing or camera differs from the reference")
    for name in ("drift-4", "drift-4-ripples"):
        print(name, "bank contrast", check_drift_wall(bank_frames(root / name)), flush=True)
    print("matched across builds", len(set(a[3]) & set(b[3])), "camera poses")
    run_pair(root / "drift-4", root / "drift-4-ripples", root / "drift.mp4")


def cascade_shift(frames):
    # Compare the red channel above the crosshair, away from both
    # edges and the hotbar. Include reverse motion and a still control.
    samples = [(480*y+x)*3 for y in range(72, 108, 2) for x in range(210, 270, 4)]

    def error(d):
        step = d * 480 * 3
        return sum(abs(a[i] - b[i + step]) for a, b in zip(frames, frames[1:]) for i in samples)

    errors = sorted((error(d), d) for d in range(-15, 16))
    if errors[0][0] == errors[1][0]:
        raise ValueError("ambiguous cascade direction")
    return errors[0][1]


def check_cascade(still, animated, *, outlet_visible=False):
    if len(still) != 80 or len(animated) != 80:
        raise ValueError("missing cascade samples")
    for a, b in zip(still, animated):
        if len(a) != 480*272*3 or len(b) != len(a):
            raise ValueError("incomplete cascade frame")
        for y in range(272):
            # The wall ends at the white target outline. The lower outlet
            # widens until it meets the inventory hint on row 205.
            row = y*1440
            left, right = (197, 284) if 51 <= y <= 215 else (0, 0)
            if outlet_visible and 200 <= y <= 215:
                end = 396 + (y-200)*4 if y < 205 else 326
                outlet = slice(row + 285*3, row + end*3)
                source, bed = a[outlet], b[outlet]
                if (a[row+284*3:row+285*3] != b[row+284*3:row+285*3]
                        or not all(blue > green > red for red, green, blue in
                                   zip(source[::3], source[1::3], source[2::3]))
                        or source == bed):
                    raise ValueError("outlet or target outline missing")
                right = end
            if (a[row:row+left*3] != b[row:row+left*3]
                    or a[row+right*3:row+1440] != b[row+right*3:row+1440]):
                raise ValueError("change outside the waterfall and its outlet")
    shift = cascade_shift(animated)
    if cascade_shift(still) != 0 or not 8 <= shift <= 12:
        raise ValueError("wrong cascade motion")
    return shift


def water_rgb(path):
    return subprocess.check_output([
        "ffmpeg", "-v", "error", "-i", path, "-vf", "crop=480:272:0:0",
        "-pix_fmt", "rgb24", "-f", "rawvideo", "-"], timeout=30)


def check_water_menu(frame, creative, *, flow):
    if len(frame) != 480*272*3:
        raise ValueError("incomplete camera menu")
    # The R shortcut is valid only in creative play. Check the white glyphs,
    # excluding the left menu and the animated water beyond its panel.
    def ink(y, start=252):
        return sum(frame[3*(480*v+start):3*(480*v+424)].count(b"\xff\xff\xff")
                   for v in range(y, y+10))
    if (ink(100) > 20) != creative or any(ink(y) <= 20 for y in (67, 82, 122, 137, 152)):
        raise ValueError("missing water guide or wrong day/night shortcut")
    # FLOW includes "4 M" to the right of the BASIC label.
    if (ink(122, 380) > 20) != flow:
        raise ValueError("wrong water effect selected")


def check_returned_water(wet, restored):
    # Only the stream to the right of the selected source changes phase.
    if len(wet) != 480*272*3 or len(restored) != len(wet):
        raise ValueError("incomplete channel capture")
    for y in range(272):
        length = 280 if 60 <= y < 170 else 480
        span = slice(1440*y, 1440*y + length*3)
        if wet[span] != restored[span]:
            raise ValueError("source, bank or HUD changed after returning the water")
    i = (480*110+230)*3
    r, g, b = wet[i:i+3]
    if r < 85 or b-g <= 16 or g-r <= 17:
        raise ValueError("missing or opaque water source")


def verify_water_switch(dest, place):
    shots = dest / ("water-" + place)

    def read(key):
        return water_rgb(shots / (key + ".png"))

    # Clouds can cross the margins of a paused scene. Check the settings
    # panel itself, then compare the full views at matching times below.
    def panel(frame):
        return b"".join(frame[(y*480+236)*3:(y*480+448)*3] for y in range(34, 200))

    before, after = read("before"), read("after")
    basic, off, flow, held = map(read, ("basic", "off", "flow", "held"))
    if panel(basic) != panel(off) or panel(flow) != panel(held) or panel(basic) == panel(flow):
        raise ValueError("water setting did not round trip")
    creative = place in ("tank", "coast")
    check_water_menu(basic, creative, flow=False)
    check_water_menu(flow, creative, flow=True)
    frames = bank_frames(shots)
    if place == "cascade":
        control = dest / "water-cascade-basic"
        for key, values in (("before", before), ("after", after)):
            if values != water_rgb(control / (key + ".png")):
                raise ValueError("waterfall did not return to BASIC")
        print("cascade shift", check_cascade(bank_frames(control), frames, outlet_visible=True), flush=True)
    elif before != after:
        raise ValueError(f"restoring BASIC changed the view in {place}")
    elif place in ("east", "west"):
        check_slope([before], frames, place)
    elif len(set(frames)) != 1 or frames[0] == before:
        raise ValueError("still water did not change or acquired a current")


def check_bend_bank(frames):
    """Inspect the two stone tops at the lower bend, before the eye resurfaces."""
    if len(frames) != 80 or any(len(f) != 480*272*3 for f in frames):
        raise ValueError("incomplete bend capture")
    for t in range(39, 45):
        f = frames[t]
        anchor = (170*480+350)*3
        r, g, b = f[anchor:anchor+3]
        if not 40 < r < g < b < 180 or g > 135:
            raise ValueError(f"missing submerged bank at frame {t}")
        # This patch stays over a shaded stone bank or water. Sunlit
        # terrain visible through a crack is bright in both red and green.
        for y in range(142, 203):
            for x in range(258, 370):
                i = (480*y+x)*3
                if f[i] > 135 and f[i+1] > 135:
                    raise ValueError(f"gap in lower bank at frame {t}, pixel {x},{y}")


def check_bank_gap(root):
    """Keep the same route and change only the water rendering."""
    results = []
    common = None
    for name, radius, extra in (("bend-0", 0, {}),
                                ("bend-4-ripples-grade", 4, dict(ripples=True, grade=True)),
                                ("bend-4-ripples-grade-falls", 4, dict(ripples=True, grade=True, falls=True))):
        source, saved, _, poses = capture(root, "bend", radius, **extra)
        check_bend_bank(bank_frames(root / name))
        common = set(poses) if common is None else common.intersection(poses)
        results.append((source, saved, poses[-1][0]))
    if len(common) < 180 or len({r[0] for r in results}) != 1:
        raise ValueError("bank trials need the same island and camera path")
    if len({r[2] for r in results}) != 1 or len({r[1] for r in results}) != 1:
        raise ValueError("bank trials ended at different ticks or saves")
    print("bend", len(common), "shared poses, identical save bytes", len(results[0][1]), flush=True)
    run_pair(root / "bend-0", root / "bend-4-ripples-grade-falls", root / "bank.mp4")


def check_falls(root):
    for place in ("cascade", "elbow", "bend", "east"):
        control = capture(root, place, 4, ripples=True, grade=True)
        trial = capture(root, place, 4, ripples=True, grade=True, falls=True)
        shared = len(set(control[3]) & set(trial[3]))
        if (control[0] != trial[0] or shared < 180
                or abs(control[3][-1][0] - trial[3][-1][0]) > 1
                or control[3][-1][0] == trial[3][-1][0] and control[1] != trial[1]):
            raise ValueError("waterfall poses or game state changed")
        print(place, "shared poses", shared, flush=True)
        left = root / f"{place}-4-ripples-grade"
        right = root / (left.name + "-falls")
        if place == "bend":
            for path in (left, right):
                check_bend_bank(bank_frames(path))
        if place == "cascade":
            print("down", check_cascade(bank_frames(left), bank_frames(right)), flush=True)
        if place in ("elbow", "east") and bank_frames(left) != bank_frames(right):
            raise ValueError("horizontal flow changed in waterfall build")
        if place != "east":
            run_pair(left, right, root / (place + ".mp4"))


def run_pair(left, right, output):
    subprocess.run(["ffmpeg", "-v", "error", "-n", "-framerate", "20", "-i",
                    left / "%03d.png", "-framerate", "20", "-i",
                    right / "%03d.png", "-filter_complex",
                    "[0:v]crop=480:272:0:0[a];[1:v]crop=480:272:0:0[b];[a][b]hstack",
                    "-an", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "13",
                    "-movflags", "+faststart", output], check=True, timeout=60)


def check_banks(root, pack=None):
    for direction in ("east", "west"):
        ref = capture(root, direction, 4, pack=pack)
        moved = capture(root, direction, 4, ripples=True, pack=pack)
        # Each save is checked at its actual tick against PC play.
        # PAUSE can land one tick earlier on a different build.
        if (ref[0] != moved[0] or ref[3][0][1:] != moved[3][0][1:]
                or abs(ref[3][-1][0] - moved[3][-1][0]) > 1
                or ref[3][-1][0] == moved[3][-1][0] and ref[1] != moved[1]):
            raise ValueError("different channel, timing or camera")
        compare_bank(root / f"{direction}-4", root / f"{direction}-4-ripples", direction)
    bank_movie(root)


def water_row(frame, x, start, stop):
    for y in range(start, stop):
        i = (480*y+x)*3
        r, g, b = frame[i:i+3]
        if b-g > 16 and g-r > 17:
            return y
    raise ValueError("missing waterline")


def check_slope(reference, frames, direction):
    # Look just below the opposite bank, well away from the crosshair.
    columns = (82, 162, 198, 365, 400)
    flat = (116,)*len(columns)
    def line(frame):
        return tuple(water_row(frame, x, 110, 161) for x in columns)

    if any(line(f) != flat for f in reference):
        raise ValueError("the reference waterline is not level")
    rows = line(frames[0])
    downhill = rows if direction == "east" else rows[::-1]
    if (downhill[-1]-downhill[0] < 16 or any(a >= b for a, b in zip(downhill, downhill[1:]))
            or any(line(f) != rows for f in frames)):
        raise ValueError("the stream does not descend steadily")
    for f in frames:
        if f[:116*1440] != reference[0][:116*1440] or f[188*1440:] != reference[0][188*1440:]:
            raise ValueError("unexpected change off the water")
    shift = bank_shift(frames)
    if not 7 <= (shift if direction == "east" else -shift) <= 11:
        raise ValueError("the texture flows uphill or at the wrong speed")
    print(direction, "bank rows", rows, "shift", shift, flush=True)


def check_refill(frames):
    # At the old source a stale opaque cube is more saturated than
    # either the transparent surface or the exposed bed.
    pixels = [(480*y+x)*3 for x, y in ((218, 80), (230, 110), (226, 137))]
    if len(frames) != 80 or any(f[i] < 85 and f[i+2]-f[i+1] > 20 for f in frames for i in pixels):
        raise ValueError("incomplete capture or opaque flash at the source")
    i = pixels[1]
    wet = [f[i+2]-f[i+1] > 16 and f[i+1]-f[i] > 17 for f in frames]
    if not all(wet[:18]) or any(wet[33:48]) or not all(wet[56:]):
        raise ValueError("the source did not drain and fill again")


def check_grade_images(root):
    for place in ("refill", "drift", "east", "west", "coast", "tank"):
        left = root / (place + "-4-ripples")
        right = root / (left.name + "-grade")
        a, b = bank_frames(left), bank_frames(right)
        if place in ("east", "west"):
            check_slope(a, b, place)
        elif place == "drift":
            check_drift_wall(a)
            # A lip at the four-metre cutoff hides the far wall at entry.
            lip = [water_row(f, 328, 20, 110) for f in b[:10]]
            if min(lip) < 55 or any(abs(x-y) > 4 for x, y in zip(lip, lip[1:])):
                raise ValueError("raised or jumping end of channel")
            print("drift", lip, check_drift_wall(b, sloped=True), flush=True)
        elif place == "refill":
            check_refill(b)
        else:
            if a != b:
                raise ValueError(f"changed still water at {place}")
            continue
        run_pair(left, right, root / (place + ".mp4"))


def check_spring_hud(off, on):
    # The water is shallow in both runs. Verify the SOURCE indicator
    # independently of the survival inventory total after each press.
    if len(off) != 80 or len(on) != 80 or any(len(f) != 480*272*3 for f in (*off, *on)):
        raise ValueError("incomplete renewal capture")

    def panels(frame):
        def crop(x, right, y, bottom):
            return b"".join(frame[(row*480+x)*3:(row*480+right)*3] for row in range(y, bottom))

        return crop(176, 318, 12, 30), crop(122, 148, 208, 223)

    def stages(frames):
        states = []
        for start in (0, 35, 70):
            values = {panels(frame) for frame in frames[start:start+10]}
            if len(values) != 1:
                raise ValueError("unsettled channel status")
            states.append(values.pop())
        return states

    start, first, second = stages(off)
    other, again, final = stages(on)
    if (start != other or start[0] == first[0] or first != second
            or start[0] != again[0] or start[0] != final[0]
            or first[1] != again[1] or len({start[1], again[1], final[1]}) != 3):
        raise ValueError("unexpected source or inventory after repeated collection")


def check_renewal(root):
    for place in ("spring", "refill"):
        off = capture(root, place, 4, ripples=True, grade=True)
        on = capture(root, place, 4, ripples=True, grade=True, renew=True)
        if (off[0] != on[0] or off[2] != on[2] or off[3][0][1:] != on[3][0][1:]
                or len(set(off[3]) & set(on[3])) < 180):
            raise ValueError("different starting channel, input ticks or view")
        if place == "spring" and off[1] == on[1]:
            raise ValueError("two collections must change the inventory")
        if place == "refill" and off != on:
            raise ValueError("a single source changed after enabling renewal")
        left = root / (place + "-4-ripples-grade")
        right = root / (left.name + "-renew")
        if place == "spring":
            check_spring_hud(bank_frames(left), bank_frames(right))
        elif bank_frames(left) != bank_frames(right):
            raise ValueError("the single source control changed on screen")
        run_pair(left, right, root / (place + ".mp4"))
        print(place, len(set(off[3]) & set(on[3])), "common poses",
              "same pad", off[2] == on[2], "same save", off[1] == on[1], flush=True)


def check_grade(root):
    pack = grade_trials(root)
    check_grade_images(root)
    export_grade(root, pack)


def export_grade(root, pack):
    hashes = {json.loads(path.read_text())["sha256"]
              for path in root.glob("*-4-ripples-grade/metrics.json")}
    pbp = (ROOT / "build/timing-ppsspp-shallows-4-ripples-grade/EBOOT.PBP").read_bytes()
    if hashes != {hashlib.sha256(pbp).hexdigest()}:
        raise ValueError("waterline build changed during playback")
    archive = ROOT / "build" / f"water-grade-{root.name}.zip"
    with zipfile.ZipFile(archive, "x", zipfile.ZIP_DEFLATED) as z:
        for name, data in pack.items():
            z.writestr("memstick/PSP/FARCRAFT_PREVIEW/" + name, data)
        z.writestr("EBOOT.PBP", pbp)
        z.write(ROOT / "LICENSE", "LICENSE")
        z.write(ROOT / "THIRD_PARTY_NOTICES.md", "THIRD_PARTY_NOTICES.md")
        z.writestr("README.txt", f"""FarCraft PSP   PPSSPP only
SHA-256 {hashes.pop()}

Extract to a fresh directory. Use memstick as a separate virtual Memory Stick.
Open EBOOT.PBP. START, WORLD, choose a slot with Left or Right. Press × twice, then START.
1   View a channel from the bank.
2   Keep the stick still. Hold L for half a second to collect the source, wait for the
    water to clear, then tap R to put it back. The water slot is already selected.
3   Release the stick and let the current carry you across the chunk boundary.

PPSSPP 専用。新しい場所に展開し、memstick を専用のメモリースティックに指定します。
EBOOT.PBP を開き、START、WORLD、左右で枠を選び、× を 2 回、START で再開します。
1 は岸から水面を観察します。2 は視点を動かさずに L を約半秒押し、水源を回収します。
水が引いたら R を一度押して戻します。3 はスティックから手を離すと水流で移動します。
""")
    print(archive, flush=True)


def grade_trials(root):
    # Keep the observation platform, a survival edit and the drifting
    # player in separate slots. Use a separate stick for the reverse flow.
    with TemporaryDirectory(dir=LOCAL) as tmp:
        pack = {}
        for place, slot in zip(("east", "refill", "drift"), "ACE", strict=True):
            path = Path(tmp) / (slot + ".FCS")
            subprocess.run([PROBE, place, path], check=True)
            pack[path.name] = path.read_bytes()
    for place in ("refill", "drift", "east", "west", "coast", "tank"):
        slots = pack if place in ("east", "refill", "drift") else None
        ref = capture(root, place, 4, ripples=True, pack=slots)
        new = capture(root, place, 4, ripples=True, grade=True, pack=slots)
        matched = len(set(ref[3]) & set(new[3]))
        if (ref[0] != new[0] or matched < 180 or abs(ref[3][-1][0] - new[3][-1][0]) > 1
                or ref[3][-1][0] == new[3][-1][0] and ref[2] == new[2] and ref[1] != new[1]):
            raise ValueError("channel, camera, input replay or final save differs")
        print(place, "common poses", matched, "same keys", ref[2] == new[2],
              "same final save", ref[1] == new[1], flush=True)
        if place in ("coast", "tank") and ref != new:
            raise ValueError("still water requires the same inputs, poses and saves")
    return pack


def check_pack(root):
    with TemporaryDirectory(dir=LOCAL) as tmp:
        pack = {}
        for place, slot in zip(CHANNELS, "ACE"):
            path = Path(tmp) / (slot + ".FCS")
            subprocess.run([PROBE, place, path], check=True)
            pack[path.name] = path.read_bytes()
    check_drift(root, pack)
    check_banks(root, pack)
    hashes = {json.loads((root / f"{place}-4-ripples/metrics.json").read_text())["sha256"]
              for place in CHANNELS}
    if len(hashes) != 1:
        raise ValueError("preview build changed during playback")
    archive = ROOT / "build" / f"water-{root.name}.zip"
    with zipfile.ZipFile(archive, "x", zipfile.ZIP_DEFLATED) as z:
        for name, data in pack.items():
            z.writestr("memstick/PSP/FARCRAFT_PREVIEW/" + name, data)
        z.writestr("README.txt", f"""FarCraft PSP   PPSSPP only
build/timing-ppsspp-shallows-4-ripples/EBOOT.PBP
SHA-256 {hashes.pop()}

Unzip in a new directory. Use memstick as a separate virtual Memory Stick.
Press START, choose WORLD and select a slot with Left or Right. Press × twice, then START. Leave the stick at rest.
1 flows right, 2 flows left, 3 carries the player across a chunk boundary.

新しい場所に展開し、memstick を PPSSPP の専用メモリースティックに指定します。
START で WORLD を選び、左右で枠を選択、× を 2 回、START で再開。
1 は右向き、2 は左向き。3 はスティックを離すと水流で移動します。
""")
    print(archive, flush=True)


def check_still(root):
    for place in ("coast", "tank"):
        ref = capture(root, place, 4)
        trial = capture(root, place, 4, ripples=True)
        if ref != trial:
            raise ValueError("static comparison needs the same inputs, poses and saves")
        if bank_frames(root / f"{place}-4") != bank_frames(root / f"{place}-4-ripples"):
            raise ValueError("animation changed the still water")
        print(place, "80 still water frames match", flush=True)


def trial_pack(folder):
    # A synthetic 16x16 calibration pattern. Never open the developer's local artwork.
    from terrain_tiles import compile_pack
    path = folder / "test.png"
    subprocess.run(["ffmpeg", "-v", "error", "-n", "-f", "lavfi", "-i",
                    "nullsrc=s=16x16,format=gray,geq=lum='122+68*sin(PI*X/2+1.2*cos(PI*Y/8))+38*sin(3*PI*X/8+PI*Y/8)+16*cos(PI*Y/2)'",
                    "-frames:v", "1", "-threads", "1", path], check=True, timeout=15)
    manifest = folder / "manifest.json"
    tile = {"band": "liquid", "file": path.name, "creator": "FarCraft PSP",
            "source": "test pattern", "license": "MIT", "redistributable": True}
    manifest.write_text(json.dumps({"version": 1, "tiles": [tile]}))
    return compile_pack(manifest)


def check_distant_water(reference, local):
    # The sea between the pillars shares the liquid band. Check changes
    # there against BOTH water tints instead of masking the whole horizon.
    def water(pixel):
        red, green, blue = pixel
        return green-red >= 50 and blue-green >= 24

    count = 0
    for i in range(0, 62*1440, 3):
        a, b = reference[i:i+3], local[i:i+3]
        if a != b:
            if not water(a) or not water(b):
                raise ValueError("terrain or HUD changed beside the sea")
            count += 1
    if count < 1000:
        raise ValueError("the distant water did not use the new pattern")
    return count


def check_tiles(root):
    with TemporaryDirectory(dir=LOCAL) as tmp:
        pack = trial_pack(Path(tmp))
    broken = bytearray(pack)
    broken[40] ^= 1
    ref = capture(root, "east", 4, ripples=True)
    control = bank_frames(root / "east-4-ripples")
    for state, payload in [("DEFAULT", None), ("INVALID", broken), ("LOCAL", pack)]:
        folder = root / state
        folder.mkdir()
        trial = capture(folder, "east", 4, ripples=True, tiles=(state, payload))
        if ref != trial:
            raise ValueError("tile import changed the input, camera or save")
        frames = bank_frames(folder / "east-4-ripples")
        if state != "LOCAL":
            if frames != control:
                raise ValueError("built-in tiles changed on fallback")
            print(state, "80 fallback images match", flush=True)
            continue
        sea = check_distant_water(control[0], frames[0])
        print("changed still sea pixels", sea, flush=True)
        counts = []
        for a, b in zip(control, frames):
            if a[:62*1440] != control[0][:62*1440] or b[:62*1440] != frames[0][:62*1440]:
                raise ValueError("animated the distant water")
            if a[62*1440:116*1440] != b[62*1440:116*1440] or a[188*1440:] != b[188*1440:]:
                raise ValueError("local water tile changed the bank or HUD")
            counts.append(sum(abs(a[i]-b[i]) > 10 for i in range(116*1440+1, 188*1440, 3)))
        shift = bank_shift(frames)
        print("tile pack", len(pack), "green differences", min(counts), max(counts),
              "flow shift", shift, flush=True)
        if min(counts) < 1000 or not 7 <= shift <= 11:
            raise ValueError("local water pattern is missing or moving the wrong way")
    movie = root / "tiles.mp4"
    run_pair(root / "east-4-ripples", root / "LOCAL/east-4-ripples", movie)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    trials = parser.add_mutually_exclusive_group()
    trials.add_argument("--bank-gap", action="store_true", help="Inspect the submerged bend across three water modes")
    trials.add_argument("--falls", action="store_true", help="Compare cascade, observer and moving viewpoints")
    trials.add_argument("--renew", action="store_true", help="Compare one and two sources with repeated mining")
    trials.add_argument("--grade", action="store_true", help="Check channel grades, source edits and still water")
    trials.add_argument("--tiles", action="store_true", help="Check a local test tile and fallback paths")
    trials.add_argument("--still", action="store_true", help="Check the coast and tank for false flow")
    trials.add_argument("--pack", action="store_true", help="Test and export all three channel slots")
    trials.add_argument("--drift", action="store_true", help="Compare flowing water while drifting")
    trials.add_argument("--ripples", action="store_true", help="Observe both flows from the same bank")
    trials.add_argument("--wade", action="store_true", help="Replay the analog stick at fixed ticks")
    args = parser.parse_args()
    os.umask(0o077)
    root = ROOT / "results/videos" / f"shallows-{secrets.token_hex(4)}"
    root.mkdir(parents=True)
    print(root, flush=True)
    if args.bank_gap:
        return check_bank_gap(root)
    if args.falls:
        return check_falls(root)
    if args.renew:
        return check_renewal(root)
    if args.grade:
        return check_grade(root)
    if args.tiles:
        return check_tiles(root)
    if args.still:
        return check_still(root)
    if args.pack:
        return check_pack(root)
    if args.drift:
        return check_drift(root)
    if args.ripples:
        return check_banks(root)
    for place in (("wade",) if args.wade else ("coast", "tank")):
        ref = capture(root, place, 0)
        for radius in (4, 8):
            other = capture(root, place, radius)
            if (args.wade and other[0] != ref[0]) or (not args.wade and other != ref):
                raise ValueError("save, input or camera path differs from the reference")
        compare(root, place)


if __name__ == "__main__":
    main()
