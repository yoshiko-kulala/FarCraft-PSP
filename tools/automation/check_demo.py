"""Replay a seed-7 PBP. Use only an isolated emulated memory stick."""
import hashlib
import argparse
import os
from pathlib import Path
import secrets
import shutil
import struct
import subprocess
from tempfile import TemporaryDirectory
import zlib

from run_benchmark import LOCAL, ROOT, verify
from play_timing import EDIT_PREVIEWS, LAVA_REUSE, check_preview, lava_reuse, recall_counts
from check_shallows import (
    bank_frames, check_bend_bank, check_returned_water, check_water_menu, verify_water_switch, water_rgb,
)

SELECT, START, UP, DOWN, CROSS, L, R = 1, 8, 16, 64, 16384, 256, 512


def check_wagon_strip(raw, blocked):
    """Check the 35 character cells and the margins in the cargo banner."""
    if len(raw) != 294 * 18 * 3:
        raise ValueError("incomplete freight banner")
    expected = "WATER PAIL X64  BAG " + ("936  FREE UP 1" if blocked else "935  UP UNLOAD")
    ink = [0] * 35
    dark = bytes.fromhex("182332")
    for y in range(18):
        for x in range(4, 294):
            i = (294*y + x)*3
            px = raw[i:i+3]
            if px == dark:
                continue
            if px != b"\xff"*3 or not (11 <= x < 291 and 5 <= y < 13):
                raise ValueError("freight label extends outside the banner")
            ink[(x-11)//8] += 1
    if any(n < 6 if ch != " " else n != 0 for ch, n in zip(expected.ljust(35), ink)):
        raise ValueError("missing cargo, inventory or unloading hint")


def check_junction_pixels(frame, chosen, *, blocked=False):
    """Inspect the seat marker and every connected exit on the north-up HUD."""
    if len(frame) != 480 * 272 * 3:
        raise ValueError("incomplete junction frame")
    points = [(325, 47), (339, 61), (325, 75), (311, 61)]
    selected = "ff7168" if blocked else "65eba2"
    target = ["647996", "647996", "182332", "647996"]
    target[chosen] = selected
    for (x, y), expected in zip([(325, 61), *points], ["ffdc80", *target]):
        if not frame.startswith(bytes.fromhex(expected), (480*y + x)*3):
            raise ValueError(f"wrong junction marker at {x},{y}")


def check_deck_pixels(raw, night):
    """The front lane faces left. The body briefly clears its opaque surface."""
    width, size = 148, 148 * 40 * 3
    if len(raw) != size * 60:
        raise ValueError("incomplete deck capture")
    frames = [raw[i:i+size] for i in range(0, len(raw), size)]
    visible = []
    for i, frame in enumerate(frames):
        if frame == frames[0]:
            continue
        xs = [j // 3 % width for j in range(0, size, 3) if frame[j:j+3] != frames[0][j:j+3]]
        if not night or not 1 <= i < 20 or not 20 <= len(xs) <= 200:
            raise ValueError("unexpected changes above the lane")
        visible.append((i, sum(xs) / len(xs)))
    if night and (len(visible) < 2 or visible[0][1] - visible[-1][1] < 6):
        raise ValueError("missing downstream motion")
    print("visible above lane", len(visible), "of 60", flush=True)


def verify_deck(folder, name):
    ffmpeg = shutil.which("ffmpeg")
    if not ffmpeg:
        print("FFmpeg missing, skipping deck pixel checks", flush=True)
        return
    raw = subprocess.check_output([ffmpeg, "-v", "error", "-i", folder / f"{name}-%03d.png",
                                    "-vf", "crop=148:40:160:96", "-pix_fmt", "rgb24",
                                    "-f", "rawvideo", "-"], timeout=45)
    check_deck_pixels(raw, name == "deck_night")


def check_turnout_frames(folder, prefix, passenger):
    ffmpeg = shutil.which("ffmpeg")
    if not ffmpeg:
        print("FFmpeg missing, skipping junction pixel checks", flush=True)
        return
    for i, stage in enumerate(("north", "east", "north-again", "east-again")):
        frame = subprocess.check_output([ffmpeg, "-v", "error", "-i", folder / f"{prefix}-{stage}.png",
                                         "-vf", "crop=480:272:0:0", "-pix_fmt", "rgb24",
                                         "-f", "rawvideo", "-"])
        check_junction_pixels(frame, i % 2, blocked=passenger)


def check_rack_frame(frame, bag, chest, *, stale=False, warning=False):
    """The two bars show current quantities. The arrow requires room for another take."""
    if len(frame) != 480 * 272 * 3:
        raise ValueError("short rack frame")
    mint = bytes.fromhex("67eaaf")
    for x, count, color in [(44, bag, mint), (264, chest, bytes.fromhex("ffdc80"))]:
        width = (172 * count + 998) // 999
        row = (480 * 116 + x) * 3
        expected = color * width + bytes.fromhex("162130") * (172 - width)
        if frame[row:row+len(expected)] != expected:
            raise ValueError(f"wrong rack stock at {x} for {count}")
    if frame.startswith(mint, (480*93+237)*3) != (bag < 999 and not stale):
        raise ValueError("unexpected rack transfer arrow")
    status = bytes.fromhex("f47975") if warning else mint
    if not frame.startswith(status, (480*180+33)*3):
        raise ValueError("wrong rack receipt or warning")


def verify_rack(dest):
    ffmpeg = shutil.which("ffmpeg")
    if not ffmpeg:
        raise RuntimeError("FFmpeg is required to check the chest displays")
    for slot, before, taken in [("low", 0, 949), ("mid", 949, 31), ("high", 980, 19)]:
        for stage, amount in [("plan", 0), ("done", taken)]:
            png = dest / f"rack-{slot}-{stage}.png"
            frame = subprocess.check_output([ffmpeg, "-v", "error", "-i", png,
                                             "-vf", "crop=480:272:0:0", "-pix_fmt", "rgb24",
                                             "-f", "rawvideo", "-"])
            check_rack_frame(frame, before + amount, 999 - amount)
    print("three transfers, six stock previews and capacity checks passed", flush=True)


def check_transfer_feedback(dest):
    """The second press must only replace the receipt with the capacity warning."""
    stages = ("take", "full", "denied")
    paths = [dest / f"chest-{stage}.png" for stage in stages]
    if len({p.read_bytes() for p in paths}) != 3:
        raise ValueError("chest preview, transfer and warning must be distinct")
    ffmpeg = shutil.which("ffmpeg")
    if not ffmpeg:
        print("FFmpeg missing, skipping chest region comparison", flush=True)
        return
    take, full, denied = [
        subprocess.check_output([ffmpeg, "-v", "error", "-i", p, "-vf", "crop=480:272:0:0",
                                 "-pix_fmt", "rgb24", "-f", "rawvideo", "-"])
        for p in paths]
    stride = 480 * 3
    if any(len(f) != stride * 272 for f in (take, full, denied)):
        raise ValueError("short chest frame")
    if (take[:174*stride] == full[:174*stride] or full[:174*stride] != denied[:174*stride]
            or full[198*stride:] != denied[198*stride:]):
        raise ValueError("denied transfer changed the displayed stock")
    arrow = 93 * stride + 237 * 3
    if take[arrow:arrow+3] != bytes.fromhex("67eaaf") or full[arrow:arrow+3] == take[arrow:arrow+3]:
        raise ValueError("transfer arrow remained available at the pack limit")
    i = 180 * stride + 33 * 3
    if full[i:i+3] != bytes.fromhex("67eaaf") or denied[i:i+3] != bytes.fromhex("f47975"):
        raise ValueError("missing transfer success or full pack warning")


def check_placement_pixels(frame, stage):
    """Check the mint wire in the central field of the side-aim fixture."""
    if len(frame) != 480 * 272 * 3:
        raise ValueError("incomplete placement frame")
    mint = b"\x67\xea\xab"
    # Exclude the hotbar, equipment and status text. Only the preview
    # and scenery are visible in this part of the captured test island.
    counts = [sum(frame.startswith(mint, (480*y + x)*3) for x in range(145, 322))
              for y in range(30, 201)]
    top = sum(counts[:74])
    bottom = sum(counts[86:])
    total = sum(counts)
    if stage == "block-side":
        valid = top > 100 and bottom > 100
    elif stage == "cart-above":
        valid = top > 100 and bottom == 0
    else:
        valid = total == 0
    if not valid:
        raise ValueError(f"{stage}: unexpected wire pixels ({top} top, {bottom} bottom)")
    return total


def check_camp_strip(rgb, registered, *, blocked=False):
    """Verify the accent, label bounds and spacing at the targeted camp."""
    if len(rgb) != 294*18*3:
        raise ValueError("incomplete camp hint")
    mark = bytes.fromhex("f47975" if blocked else "65eba2" if registered else "ffdc80")
    ink, dark = b"\xff"*3, bytes.fromhex("182332")
    visible = set()
    for y in range(18):
        row = rgb[y*294*3:(y+1)*294*3]
        if not row.startswith(mark*4):
            raise ValueError("camp status color mismatch")
        for x in range(4, 294):
            pixel = row[x*3:x*3+3]
            if pixel == ink and 5 <= y < 13:
                visible.add((x-11)//8)
            elif pixel != dark:
                raise ValueError("camp hint outside its backing")
    if blocked:
        label = "CAMP   HOME BLOCKED  CHECK ABOVE" if registered else "CAMP   BLOCKED  CHECK ABOVE"
    else:
        label = "CAMP   HOME SET" if registered else "CAMP   UP SET HOME"
    if visible != {i for i, char in enumerate(label) if char != " "}:
        raise ValueError(f"expected {label}")


def check_camp_icons(pack, hotbar):
    if len(pack) != 3 or pack != hotbar:
        raise ValueError("equipment differs between pack and hotbar")
    shapes = []
    for tile, color in zip(pack, ("d9f2fa", "ffce69", "ffbc70")):
        pixels = [tile[i:i+3] for i in range(0, len(tile), 3)]
        shape = {i for i, pixel in enumerate(pixels) if pixel != bytes.fromhex("162130")}
        if (len(tile) != 768 or not 60 <= len(shape) <= 180 or
                pixels.count(bytes.fromhex(color)) < 8 or
                any(len(shape ^ other) < 30 for other in shapes)):
            raise ValueError("missing or indistinguishable equipment icon")
        shapes.append(shape)


def verify_camp(folder):
    ffmpeg = shutil.which("ffmpeg")
    if not ffmpeg:
        print("FFmpeg missing, skipping camp pixel checks", flush=True)
        return

    def sample(stage, crop):
        return subprocess.check_output([ffmpeg, "-v", "error", "-i", folder / f"armored-{stage}.png",
                                        "-vf", "crop="+crop, "-pix_fmt", "rgb24",
                                        "-f", "rawvideo", "-"], timeout=30)

    tiles = [sample("camp", f"16:16:{x}:{y}") for x, y in ((179, 91), (322, 91), (322, 122))]
    check_camp_icons(tiles, [sample(stage, "16:16:72:237") for stage in ("worn", "equipped", "home")])
    check_camp_strip(sample("placed", "294:18:174:12"), False)
    check_camp_strip(sample("home", "294:18:174:12"), True)


def check_gear_stock(frame, empty=False):
    """Show the warning only when there is neither equipped gear nor a spare."""
    if len(frame) != 480 * 272 * 3:
        raise ValueError("incomplete equipment frame")
    stripe = bytes.fromhex("ffdc80") * 4
    rows = sum(frame.startswith(stripe, (480*y + 326)*3) for y in range(205, 224))
    if rows != (19 if empty else 0):
        raise ValueError("wrong placement warning for current gear stock")


def check_guard_pixels(frame, hp, action):
    check_gear_stock(frame, empty=action == "EMPTY")
    # Check the full HP stripe including the empty part. The text check only
    # measures word spacing so it does not depend on copying a glyph set.
    for y in range(201, 205):
        for x in range(80):
            red = frame.startswith(bytes.fromhex("f47975"), (480*y + 20 + x)*3)
            if red != (x < 4 * hp):
                raise ValueError(f"wrong guard health bar for HP {hp}")
    label = {"EQUIPPED": "GUARD EQUIPPED", "EMPTY": "GUARD  EMPTY",
             "EQUIP": "GUARD  R EQUIP"}[action]
    for i, char in enumerate(label.ljust(15)):
        ink = any(frame.startswith(bytes.fromhex("ffffff"), (480*y + 248 + 8*i + x)*3)
                  for y in range(241, 249) for x in range(8))
        if ink != (char != " "):
            raise ValueError(f"wrong hotbar spacing for {label}")


def verify_guard(folder, stock, group):
    ffmpeg = shutil.which("ffmpeg")
    if not ffmpeg:
        print("FFmpeg missing, skipping guard pixel checks", flush=True)
        return
    spare = stock == "spare"
    after = "EQUIPPED" if spare else "EMPTY"
    broken = "EQUIP" if spare else "EMPTY"
    stages = [("worn", 20, "EQUIPPED"), ("broken", 16, broken),
              ("next", 16, after), ("landed", 12 if spare else 9, after)]
    if group == "guard_reload":
        stages.append(("restored", 16, broken))
    for key, hp, action in stages:
        png = folder / f"{group}-{stock}-{key}.png"
        frame = subprocess.check_output([ffmpeg, "-v", "error", "-i", png,
                                         "-vf", "crop=480:272:0:0", "-pix_fmt", "rgb24",
                                         "-f", "rawvideo", "-"])
        check_guard_pixels(frame, hp, action)


def machine_accent(frame):
    if len(frame) != 480 * 272 * 3:
        raise ValueError("incomplete harvester frame")
    at = (12*480 + 292)*3
    color = frame[at:at+3]
    for y in range(12, 58):
        if not frame.startswith(color * 4, (y*480 + 292)*3):
            raise ValueError("broken harvester indicator")
    return color.hex()


def check_roof_lava(wet, dry, lit, *, variant=None):
    """The bank, source and stream brighten together. The drained bed stays dark."""
    if any(len(frame) != 480*272*3 for frame in (wet, dry)):
        raise ValueError("incomplete lava channel")
    low, high = (130, 250) if lit else (30, 100)
    for x, y in ((120, 96), (205, 95), (360, 100), (308, 39)):
        band = slice((480*y+x)*3, (480*y+x+18)*3, 3)
        if not 30 < sum(dry[band])/18 < 90 or not low < sum(wet[band])/18 < high:
            raise ValueError("wrong lava or bank light")
    edge = (480*120+13)*3
    if wet[edge:edge+54] != dry[edge:edge+54]:
        raise ValueError("distant shore changed under lava light")

    if variant in ("hue", "tone", "current", "streams", "falls"):
        # Sample the source above the crosshair, then the stone above it.
        # The red-only control deliberately reproduces a green cast.
        for y in range(70, 122):
            i = (480*y+194)*3
            if not all(175 < r < 250 for r in wet[i:i+92*3:3]):
                raise ValueError("dark or clipped lava source")
        for y in range(46, 62):
            i = (480*y+194)*3
            bank = wet[i:i+92*3]
            if not all(160 < r < 240 and g > b and (r > g if variant != "tone" else r < g)
                       for r, g, b in zip(bank[::3], bank[1::3], bank[2::3])):
                raise ValueError("wrong lava highlight hue")


def lava_shift(a, b):
    """Track the surface to the right of the fixed source in the roof trial."""
    if len(a) != 480*272*3 or len(a) != len(b):
        raise ValueError("incomplete lava flow frame")
    # The sloping left edge of the downstream face runs from (291,65)
    # to (304,162). Keep both shores, the entire source and the UI fixed.
    for y in range(272):
        width = 290 + (y-65)*13//98 if 65 <= y <= 162 else 480
        band = slice(y*1440, y*1440+3*width)
        if a[band] != b[band]:
            raise ValueError("movement outside lava stream")

    def error(offset):
        total = 0
        for y in range(73, 151, 5):
            i = 3*(y*480+334)
            j = i+3*offset
            total += sum(abs(x-z) for x, z in zip(a[i:i+345:3], b[j:j+345:3]))
        return total

    # Find the best shift without assuming a direction. Check for a clear
    # improvement over the same screen positions, not just changed pixels.
    distance, offset = min((error(k), k) for k in range(-20, 21))
    if not (12 <= offset <= 17 and 4*distance < error(0)):
        raise ValueError("missing or reversed lava flow")
    return offset


def lava_course_shift(a, b, liquid, falls):
    """Check the bend or falling wall without counting the moving lip as a fall."""
    if len(a) != 480*272*3 or len(a) != len(b):
        raise ValueError("incomplete lava course frame")
    bend = liquid == "lava-bend"
    if not bend and liquid != "lava-drop":
        raise ValueError("unknown lava course")
    # The source is just left of a sloping edge. The lower channel is
    # visible again below the hotbar. Neither the banks nor HUD should move.
    for y in range(272):
        left = right = 0
        if (90 if bend else 119) <= y <= 146:
            left, right = 258 + (y-90)*2//7, 297 + (y-90)*5//6
        elif not bend and 147 <= y <= 230:
            left, right = 274, 343 - (y-147)//4
        elif not bend and y >= 260:
            left, right = 267, 333
        start = y*1440
        if (a[start:start+left*3] != b[start:start+left*3]
                or a[start+right*3:start+1440] != b[start+right*3:start+1440]):
            raise ValueError("movement outside lava course")

    def patch(frame, x, y, w, h):
        return b"".join(frame[i:i+3*w] for i in range(3*(480*y+x), 3*(480*(y+h)+x), 1440))

    if not bend:
        lip = (289, 124, 31, 17)
        if patch(a, *lip) == patch(b, *lip):
            raise ValueError("static lava lip")
        if not falls:
            if a[147*1440:231*1440] != b[147*1440:231*1440]:
                raise ValueError("unexpected vertical lava motion")
            return 0

    x, y, w, h = (280, 98, 11, 15) if bend else (294, 161, 21, 54)
    block = patch(a, x, y, w, h)

    def error(dy):
        return sum(abs(p-q) for p, q in zip(block, patch(b, x, y+dy, w, h)))

    distance, offset = min((error(k), k) for k in range(-10, 11))
    expected = (-3, -2, -1) if bend else (5, 6, 7)
    if offset not in expected or 2*distance >= error(0):
        raise ValueError("missing or reversed lava course motion")
    return offset


def verify_lava_cycle(folder, wet, restored, dry, *, liquid="roof-lava", falls=False):
    def path(step, i):
        return folder / f"{liquid}-{step}-{i:03}.png"

    def phases(step, start, stop):
        frames = []
        for i in range(start, stop):
            png = path(step, i)
            if not frames or frames[-1].read_bytes() != png.read_bytes():
                frames.append(png)
        return frames

    # Use the two uninterrupted windows with the bucket selected. The
    # six phases must recur in order. The old bend is entirely static.
    first = phases("fill", 31, 44)
    second = phases("pour", 68, 80)
    cycle = [p.read_bytes() for p in first]
    count = 1 if liquid == "lava-bend" and not falls else 6
    if (len(cycle) != count or len(set(cycle)) != count or cycle != [p.read_bytes() for p in second]
            or wet not in cycle or restored != cycle[-1]):
        raise ValueError("lava phases did not repeat after reloading")
    # Two additional cells drain through the drop after the pickup.
    empty = 54 if liquid == "lava-drop" else 53
    if any(path(step, i).read_bytes() != dry for step, start, stop in
           (("fill", empty, 80), ("pour", 0, 10)) for i in range(start, stop)):
        raise ValueError("empty channel still moving")
    frames = [water_rgb(p) for p in first]
    shifts = [lava_shift(a, b) if liquid == "roof-lava" else lava_course_shift(a, b, liquid, falls)
              for a, b in zip(frames, frames[1:])]
    print("lava motion in pixels", shifts, flush=True)


def quarry_frame(frame, *, lava_light=False, variant=None):
    """Separate the mesh from the outline and the mining bar above it."""
    if len(frame) != 480 * 272 * 3:
        raise ValueError("incomplete quarry frame")

    def strip(x, y, width):
        start = 3 * (480*y + x)
        return frame[start:start+3*width]

    # A loaded basalt cube is purple, the exposed machine behind it is grey.
    pixels = b"".join(strip(210, y, 60) for y in range(90, 110))
    if lava_light:
        # Warm basalt retains a blue and red excess over green. The lit
        # machine has descending RGB except in the red-only control.
        triples = list(zip(pixels[::3], pixels[1::3], pixels[2::3]))
        purple = sum(12 <= r-g <= 24 and 14 <= b-g <= 24 for r, g, b in triples)
        if variant == "tone":
            grey = sum(1 <= g-r <= 8 and 1 <= g-b <= 20 for r, g, b in triples)
        elif variant in ("hue", "current", "streams", "falls"):
            grey = sum(1 <= r-g <= 13 and 0 <= g-b <= 14 for r, g, b in triples)
        else:
            grey = sum(1 <= r-g <= 15 and 1 <= g-b <= 20 for r, g, b in triples)
    else:
        purple = sum(b > g+18 for g, b in zip(pixels[1::3], pixels[2::3]))
        grey = sum(g >= r+5 and abs(g-b) < 10 for r, g, b in zip(
            pixels[::3], pixels[1::3], pixels[2::3]))
    if max(purple, grey) < 1100:
        raise ValueError("unrecognized quarry surface")
    outline = strip(190, 72, 100).count(bytes.fromhex("ffff87")) >= 95
    water = strip(177, 13, 1) == bytes.fromhex("60b3e3")
    progress = strip(215, 153, 50).count(bytes.fromhex("ffdc80"))
    if water == outline or progress > (10 if water else 0):
        raise ValueError("stale water label or progress after replacement")
    return purple > grey, outline, progress


def check_quarry_placement(frames, on_top):
    """A place costs one stone. Only the hand-mined cap returns to the bag."""
    def count_digits(frame):
        # The N field in the 480x272 HUD starts at x=134 for TOOL 0 DEF 0.
        def glyph(x):
            return b"".join(frame[i:i+24] for i in (
                (480*y+x)*3 for y in range(213, 221)))
        return [glyph(x) for x in (134, 142, 150)]

    nines = count_digits(frames[14])
    placed = count_digits(frames[44])
    if (len(set(nines)) != 1 or bytes.fromhex("ffffff") not in nines[0]
            or nines[:2] != placed[:2] or nines[2] == placed[2]):
        raise ValueError("expected the count to change from 999 to 998")
    if count_digits(frames[113]) != (nines if on_top else placed):
        raise ValueError("wrong count after quarry recovery")
    if on_top:
        yellow = bytes.fromhex("ffdc80")
        for frame in frames[84:94]:
            start = (153*480+215)*3
            if (yellow not in frame[start:start+150]
                    or frame.startswith(yellow, (210*480+326)*3)):
                raise ValueError("mining must show progress without a placement warning")


def verify_quarry(folder, label, require_sync, *, lava_light=False, variant=None):
    ffmpeg = shutil.which("ffmpeg")
    if not ffmpeg:
        print("FFmpeg missing, skipping quarry pixel checks", flush=True)
        return
    raw = subprocess.check_output([ffmpeg, "-v", "error", "-i", folder / f"{label}-%03d.png",
                                   "-vf", "crop=480:272:0:0", "-pix_fmt", "rgb24",
                                   "-f", "rawvideo", "-"])
    size = 480 * 272 * 3
    if len(raw) != 120 * size:
        raise ValueError("incomplete quarry sequence")
    if label != "quarry":
        check_quarry_placement([raw[i:i+size] for i in range(0, len(raw), size)], label == "quarry-top")
        return
    rows = [quarry_frame(raw[i:i+size], lava_light=lava_light, variant=variant)
            for i in range(0, len(raw), size)]
    switches = sum(a[1] != b[1] for a, b in zip(rows, rows[1:]))
    stale = sum(rock != aim for rock, aim, _ in rows)
    print("quarry switches", switches, "mesh mismatches", stale, "of", len(rows), flush=True)
    if switches < 38 or not any(bar for _, _, bar in rows):
        raise ValueError("missing quarry changes or mining input")
    if require_sync and stale:
        raise ValueError("quarry outline and mesh disagree")


def verify_machine(folder, case, shots):
    ffmpeg = shutil.which("ffmpeg")
    if not ffmpeg:
        print("FFmpeg missing, skipping harvester pixel checks", flush=True)
        return
    colors = set()
    for _, label in shots:
        frame = subprocess.check_output([ffmpeg, "-v", "error", "-i", folder / f"{label}.png",
                                         "-vf", "crop=480:272:0:0", "-pix_fmt", "rgb24",
                                         "-f", "rawvideo", "-"])
        colors.add(machine_accent(frame))
    expected = {"run": {"65eba2", "ffdc80"}, "jam": {"f47975"}, "block": {"f47975"},
                "off": {"ffdc80"}, "crop": {"ffdc80"}}
    if colors != expected[case]:
        raise ValueError(f"unexpected harvester colors for {case}: {colors}")
    print(case, "harvester panel checked", len(shots), flush=True)


def check_den_pixels(frame, case):
    if len(frame) != 480 * 272 * 3:
        raise ValueError("incomplete den frame")
    accent = {"live": ("65eba2", "80e3fc"), "stop": ("ffdc80",),
              "wall": ("f47975",), "lamp": ("f47975",)}[case]
    for y in range(12, 74):
        begin = (y*480 + 292)*3
        if frame[begin:begin+12] not in [bytes.fromhex(c)*4 for c in accent]:
            raise ValueError(f"{case}: wrong den status color")
    for y in range(45, 49):
        for x in range(150):
            rgb = "f47975" if case == "lamp" and x < 130 else "3a4659"
            if x == 40:
                rgb = "ffffff"
            begin = (y*480 + 302+x)*3
            if not frame.startswith(bytes.fromhex(rgb), begin):
                raise ValueError(f"{case}: wrong den light at {x}, {y}")


def verify_den(folder, case):
    ffmpeg = shutil.which("ffmpeg")
    if not ffmpeg:
        print("FFmpeg missing, skipping den pixel checks", flush=True)
        return
    for stage in ("start", "middle", "end"):
        frame = subprocess.check_output([ffmpeg, "-v", "error", "-i", folder / f"den-{case}-{stage}.png",
                                         "-vf", "crop=480:272:0:0", "-pix_fmt", "rgb24",
                                         "-f", "rawvideo", "-"])
        check_den_pixels(frame, case)
    print(case, "den panel checked", flush=True)


def check_sorter_pixels(frame, jammed):
    if len(frame) != 480 * 272 * 3:
        raise ValueError("incomplete filter frame")
    accent = bytes.fromhex("f47975" if jammed else "65eba2")
    for y in range(12, 72):
        start = (480*y + 292) * 3
        if frame[start:start+12] != accent * 4:
            raise ValueError("wrong filter status")


def verify_sorter(folder):
    ffmpeg = shutil.which("ffmpeg")
    if not ffmpeg:
        print("FFmpeg missing, skipping filter pixel checks", flush=True)
        return
    for stage in ("before", "changed", "flow", "end"):
        frame = subprocess.check_output([ffmpeg, "-v", "error", "-i", folder / f"sort-{stage}.png",
                                         "-vf", "crop=480:272:0:0", "-pix_fmt", "rgb24",
                                         "-f", "rawvideo", "-"])
        check_sorter_pixels(frame, stage == "before")
    print("filter status changed from blocked to available", flush=True)


def check_kiln_pixels(frame, case, step):
    """Inspect the four rows of the kiln progress meter on a 480 x 272 screen."""
    if len(frame) != 480 * 272 * 3 or not 0 <= step < 20:
        raise ValueError("invalid kiln frame or progress")
    accent = {"run": b"\x65\xeb\xa2", "full": b"\xf4\x79\x75", "empty": b"\xff\xdc\x80"}[case]
    bar = accent * (8 * step) + b"\x31\x42\x56" * (160 - 8 * step)
    for y in range(56, 60):
        left = (480 * y + 292) * 3
        if frame[left:left+12] != accent * 4 or frame[left+30:left+510] != bar:
            raise ValueError(f"{case}: expected kiln at {step}/20")


def verify_kiln(folder, case):
    ffmpeg = shutil.which("ffmpeg")
    if not ffmpeg:
        print("FFmpeg missing, skipping kiln pixel checks", flush=True)
        return
    steps = {"run": (9, 1, 1, 17), "full": (9, 19, 19, 19), "empty": (0, 0, 0, 0)}
    for stage, step in zip(("start", "first", "second", "end"), steps[case]):
        frame = subprocess.check_output([ffmpeg, "-v", "error", "-i", folder / f"kiln-{case}-{stage}.png",
                                         "-vf", "crop=480:272:0:0", "-pix_fmt", "rgb24",
                                         "-f", "rawvideo", "-"])
        check_kiln_pixels(frame, case, step)
    print(case, "kiln gauge", steps[case], flush=True)


def check_detail_warning(frame, expected):
    if len(frame) != 480 * 272 * 3:
        raise ValueError("incomplete density frame")
    stripe = sum(frame.startswith(b"\xf4\x79\x75", (480*y+x)*3)
                 for x in range(12, 16) for y in range(86, 104))
    if stripe != (72 if expected else 0):
        raise ValueError(f"unexpected detail warning: {stripe} pixels")


def verify_placement(folder, stages):
    ffmpeg = shutil.which("ffmpeg")
    if not ffmpeg:
        print("FFmpeg missing, skipping placement pixel checks", flush=True)
        return
    for stage in stages:
        frame = subprocess.check_output([ffmpeg, "-v", "error", "-i", folder / f"{stage}.png",
                                         "-vf", "crop=480:272:0:0", "-pix_fmt", "rgb24",
                                         "-f", "rawvideo", "-"])
        print(stage, check_placement_pixels(frame, stage), "wire pixels", flush=True)


def survival_route(script, prefix="first"):
    """Create island 8111 through WORLD, then replay the host controller trace."""
    buttons = [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN), (4, DOWN),
               (4.3, 4096), (4.6, 4096), (4.9, 4096), (5.2, 4096),
               (5.5, 32768), (5.8, 32768), (9.7, START)]
    screens = [(9.55, prefix + "-island")]
    buttons, screens, end = ascent_route(script, buttons, screens, prefix, record=prefix in ("forged", "armored"))
    if prefix == "armored":
        # A creature walks behind the camp during the first few updates.
        # Compare two resumptions, not a pre-pause frame to a later tick.
        screens.append((round(buttons[-4][0] + 0.25, 5), prefix + "-resumed"))
    return buttons, screens, end


def ascent_route(script, buttons, screens, prefix, *, record=False):
    # Each press is followed by seven released ticks in the Rust simulation.
    tick = 0
    for event in script.splitlines():
        key, length, *label = event.split()
        length = int(length)
        if int(key):
            buttons.append((round(10.1 + tick / 59.94, 5), int(key), round(length / 59.94, 5)))
        if label:
            screens.append((round(10.1 + (tick + length + 4) / 59.94, 5), prefix + "-" + label[0]))
        tick += length + 7
    start = 10.1 + tick / 59.94
    if record:
        # Sample the descent, workshop and return to daylight at 5 Hz.
        screens += [(10.12+i/5, f"{prefix}-{i:03}") for i in range(int((start-10.12)*5))]
    for i, key in enumerate((START, DOWN, DOWN, DOWN, CROSS, START, START, UP, CROSS)):
        buttons.append((round(start + 0.4 * i, 4), key))
    screens.extend([(round(start + 0.25, 5), prefix + "-controls"), (round(start + 1.92, 5), prefix + "-save")])
    return buttons, screens, int(start + 6)


def export_tower(path, folder, inputs, digest, *, natural=False):
    """Package only the three generated inputs, never PPSSPP settings or user saves."""
    from zipfile import ZIP_DEFLATED, ZipFile
    if folder not in ("FARCRAFT_DEV", "FARCRAFT_PREVIEW") or set(inputs) != {"A", "C", "E"}:
        raise ValueError("unexpected tower slots")
    if natural:
        english = """1   Open channel at night. Watch the front lane after one second.
2   Same channel by day. The first lane stays empty.
3   Underground outlet. Wait three seconds and press Up to take the plume."""
        japanese = """1   屋根のない高床の夜。再開 1 秒後に手前の水路に注目
2   同じ高床の昼。手前の水路に出現しない
3   地下の回収室。3 秒待って方向キー上で箱から羽を回収"""
    else:
        english = """1   Two-floor trap tower and three stone cutters
2   Upper den ready to spawn
3   Upper den stopped by a lever, lower floor still running"""
        japanese = """1   2 階建てのトラップタワーと造石機 3 台
2   上段の巣が稼働中
3   上段をレバーで停止、下段は稼働中"""
    instructions = f"""FarCraft PSP   PPSSPP
EBOOT.PBP SHA-256   {digest}

Extract into a new folder. Use memstick as a separate emulated Memory Stick.
Keep it separate from existing saves. Open the matching EBOOT.PBP.
START → WORLD → left or right → × twice → START to resume.
{english}

新しいフォルダーに展開し、memstick を専用の仮想メモリースティックとして使います。
既存のセーブと混ぜず、上記の EBOOT.PBP を開きます。
START → WORLD → 左右で選択 → × を 2 回 → START で再開します。
{japanese}
"""
    with ZipFile(path, "x", compression=ZIP_DEFLATED) as out:
        out.writestr("README.txt", instructions.encode())
        for key in "ACE":
            out.writestr(f"memstick/PSP/{folder}/{key}.FCS", inputs[key])


def main():
    parser = argparse.ArgumentParser()
    choices = ("worlds", "controls", "night", "physics", "survival", "first_tools", "first_bucket", "first_gear", "shafts", "replacement", "race",
               "foundry", "fauna", "yard", "wagon", "wagon_pail", "wagon_full", "wagon_backup", "rescue", "flooded_camp", "lava_basin", "lava_channel", "lava_stairs", "kit", "guard", "guard_reload", "copies", "ride", "archive", "workshop", "turnout", "passenger", "placement", "recovery", "density", "prefix", "chest", "warehouse", "kiln", "sorting", "den", "cutters", "unload", "rack", "quarry", "quarry_place", "machine", "swim", "dive", "natural_trap", "deck_day", "deck_night", "edge_sleep", "edge_awake", "current", "bend", "elbow", "bottleneck", "crowd", "refill", "bucket", "bucket_backup", "water_menu", "water_cascade")
    packs = parser.add_mutually_exclusive_group()
    packs.add_argument("--natural-pack", action="store_true",
                       help="verify and export the night and day platforms and underground outlet")
    packs.add_argument("--tower-pack", action="store_true",
                        help="verify three trap tower islands and export fresh PPSSPP saves under build/")
    parser.add_argument("--group", choices=("all", *choices), action="append",
                        help="repeat to test several groups on the same PBP")
    islands = ("7", "73", "971", "3419", "8111", "54321")
    parser.add_argument("--shaft-seed", choices=islands, action="append",
                        help="limit --group shafts to specific islands")
    parser.add_argument("--edit-frames", action="store_true",
                        help="capture steps around edits in the archive or workshop")
    parser.add_argument("--liquid", choices=("water", "lava", "roof-lava", "lava-bend", "lava-drop"),
                        help="limit --group bucket to one pair of fill and pour launches")
    parser.add_argument("--quarry-aligned", type=Path,
                        help="verify one extra swap against the early-pause trace from this PBP")
    parser.add_argument("--quarry-early-pause", action="store_true",
                        help="press pause one blank earlier for a separate tick-aligned save comparison")
    parser.add_argument("--quarry-reference", type=Path, help="directory of the unlit stable quarry timing control")
    parser.add_argument("--lava-reuse", choices=LAVA_REUSE,
                        help="compare one spare, three spares, grouped updates, unchanged borders, highlights and lava flow")
    parser.add_argument("--lava-bounds", action="store_true", help="limit lava relighting by Manhattan distance")
    parser.add_argument("--lava-light", action="store_true",
                        help="compare lava emission in a PPSSPP timing build for bucket or quarry")
    parser.add_argument("--flow", action="store_true",
                        help="enable FLOW before loading bucket, refill, bend or elbow in the normal PBP")
    parser.add_argument("--time-play", action="store_true",
                        help="record PPSSPP swap intervals in active play for race, archive, foundry, cutters, quarry, bucket or workshop")
    modes = parser.add_mutually_exclusive_group()
    for mode in EDIT_PREVIEWS:
        modes.add_argument(f"--preview-{mode}", dest="preview", action="store_const", const=mode,
                           help=f"test the opt-in PPSSPP {mode} build for repeated equipment edits")
    parser.add_argument("--preview-quads", action="store_true",
                        help="test the opt-in PPSSPP build with independent saves")
    parser.add_argument("--reuse-pbp", metavar="SHA256",
                        help="test the existing selected PBP only if it matches this SHA-256")
    args = parser.parse_args()
    if (args.tower_pack or args.natural_pack) and (args.group or args.time_play):
        parser.error("island packs are standalone replays without timing")
    groups = set() if args.tower_pack else set(args.group or ["all"])
    natural_slots = {"deck_night": 0, "deck_day": 1, "natural_trap": 2}
    if args.natural_pack:
        groups = set(natural_slots)
    if "all" in groups:
        groups = set(choices)
    if args.edit_frames and (not args.time_play or groups - {"archive", "workshop"}):
        parser.error("--edit-frames requires --time-play with archive or workshop")
    if args.time_play and groups - {"race", "archive", "workshop", "foundry", "cutters", "quarry", "bucket"}:
        parser.error("--time-play requires --group race, archive, foundry, cutters, quarry, bucket or workshop")
    lighting = os.environ.get("FC_LIGHTING")
    preview = args.preview or (lighting if lighting in EDIT_PREVIEWS else None)
    if preview and (args.preview_quads or lighting not in (None, preview)):
        parser.error("use one equipment preview at a time")
    if args.shaft_seed and "shafts" not in groups:
        parser.error("--shaft-seed requires the shafts group")
    if os.environ.get("FC_DEPOT_POLICY") == "poll" and groups - {"warehouse", "sorting"}:
        parser.error("the polling comparison requires --group warehouse or --group sorting")
    os.umask(0o077)
    dest = ROOT / "results/screenshots" / f"demo-{secrets.token_hex(4)}"
    dest.mkdir(parents=True)
    print(dest, flush=True)
    folder = ROOT / ("build/preview-ppsspp" if args.preview_quads else "build/demo-ppsspp")
    renderer = "splice-quads" if args.preview_quads else "stable"
    edit_ms = os.environ.get("FC_EDIT_MS") or "8"
    deferred = os.environ.get("FC_LIGHTING") == "deferred"
    if edit_ms != "8" and not (args.preview_quads and deferred and (
            edit_ms == "auto" or args.time_play and edit_ms in {"2", "4", "6"})):
        parser.error("need --preview-quads and FC_LIGHTING=deferred, use --time-play for 2/4/6 ms")
    if args.time_play:
        folder = ROOT / f"build/timing-ppsspp-{renderer}"
        if deferred:
            folder = folder.with_name(folder.name + "-edit-" + edit_ms)
    elif edit_ms == "auto":
        folder = ROOT / "build/preview-ppsspp-auto"
    early = os.environ.get("FC_MESH_ALLOC") == "early-words"
    if early:
        if not args.preview_quads or args.time_play or edit_ms != "auto":
            parser.error("early-words requires the automatic PPSSPP preview without timing")
        folder = ROOT / "build/preview-ppsspp-auto-dense"
    if preview:
        folder = ROOT / (f"build/timing-ppsspp-{preview}" if args.time_play else f"build/preview-ppsspp-{preview}")
    if args.lava_reuse in ("current", "streams", "falls") and "bucket" in groups and args.liquid not in ("roof-lava", "lava-bend", "lava-drop"):
        parser.error("the lava current comparison requires a lava test channel")
    if args.lava_reuse:
        if os.environ.get("FC_EDIT_COPY", "prefix") != "prefix":
            parser.error("--lava-reuse requires the prefix control")
        args.lava_bounds = True
    if args.lava_bounds:
        args.lava_light = True
    lava_feature = "lava-bounds" if args.lava_bounds else "lava-light"
    if bool(args.quarry_reference) != (args.lava_light and "quarry" in groups):
        parser.error("a lit quarry comparison requires --quarry-reference from an unlit timing run")
    if args.quarry_early_pause or args.quarry_aligned:
        if groups != {"quarry"} or not args.lava_reuse or (args.quarry_early_pause and args.quarry_aligned):
            parser.error("select one pause comparison with the lit quarry reuse experiment")
    if args.lava_light:
        if (not args.time_play or groups - {"bucket", "quarry"} or preview
                or args.preview_quads or lighting not in (None, "local")):
            parser.error("--lava-light requires --time-play with bucket or quarry and local lighting")
        variant = "lava-" + args.lava_reuse if args.lava_reuse else lava_feature
        folder = ROOT / f"build/timing-ppsspp-{variant}"
    expect_prefix = (renderer == "stable" and not preview and lighting in (None, "local")
                     and os.environ.get("FC_EDIT_COPY", "prefix") == "prefix")
    isolated = args.preview_quads or args.time_play or preview is not None
    if args.liquid and groups != {"bucket"}:
        parser.error("--liquid requires --group bucket alone")
    if args.flow and (isolated or not groups or groups - {"bucket", "refill", "bend", "elbow"}):
        parser.error("--flow requires bucket, refill, bend or elbow in the normal PBP")
    water_tests = {"water_menu", "water_cascade"}
    if isolated:
        if args.group and water_tests.intersection(args.group):
            parser.error("the water switch is only in the normal PBP")
        groups.difference_update(water_tests)
    save_folder = "FARCRAFT_PREVIEW" if isolated else "FARCRAFT_DEV"
    if args.reuse_pbp is None:
        with (dest / "build.log").open("wb") as log:
            if isolated:
                subprocess.run([ROOT / "tools/setup/build.sh", "rust", "ppsspp", "1"],
                               env=dict(os.environ, FC_SCENE="play", FC_RENDER=renderer,
                                        FC_LIGHTING=preview or lighting or "local",
                                        FC_TIMELINE="1" if args.time_play else "0",
                                        FC_LAVA_LIGHT=args.lava_reuse or ("bounds" if args.lava_bounds else str(int(args.lava_light))),
                                        FC_MODE="baseline", FC_SEED="7"),
                               check=True, stdout=log, stderr=subprocess.STDOUT)
            else:
                subprocess.run([ROOT / "tools/setup/demo.sh", "7"], check=True, stdout=log, stderr=subprocess.STDOUT)
    source = folder if isolated else ROOT / "build/demo"
    package = (source / "EBOOT.PBP").read_bytes()
    digest = hashlib.sha256(package).hexdigest()
    if args.reuse_pbp is not None and digest != args.reuse_pbp:
        parser.error("the existing PBP does not match --reuse-pbp")
    verify(folder, "farcraft-psp.prx")
    if package != (folder / "EBOOT.PBP").read_bytes():
        raise ValueError("copied PBP differs")
    print("PBP", digest, flush=True)
    with TemporaryDirectory(dir=LOCAL) as tmp:
        # Keep all launches on the checked bytes, even during a rebuild.
        pbp = Path(tmp) / "EBOOT.PBP"
        pbp.write_bytes(package)
        root = Path(tmp) / "PSP"
        root.mkdir()

        def run(name, buttons, screens, end, timeout=180):
            if args.flow:
                # Set the display option before loading the prepared island.
                if buttons[2:4] != [(3.4, DOWN), (3.7, DOWN)]:
                    raise ValueError("expected the LOOK SPEED row before loading")
                buttons = buttons[:3] + [(3.55, SELECT)] + buttons[3:]
                screens = [(3.675, name+"-setting"), *screens]
            keys = ",".join(f"{t}:{k}:{length[0] if length else 0.1}" for t, k, *length in buttons)
            captures = ",".join(f"{t}:{dest}/{label}.png" for t, label in screens)
            cmd = [LOCAL / "squashfs-root/bin/PPSSPPHeadless", "--graphics=software", f"--memstick={root.parent}",
                   f"--timeout-emulated={end}", f"--press={keys}", f"--screenshot-at={captures}", pbp]
            with (dest / f"{name}.log").open("wb") as log:
                subprocess.run(cmd, cwd=tmp, env=dict(os.environ, HOME=tmp), timeout=timeout, check=True,
                               stdout=log, stderr=subprocess.STDOUT)
            for _, label in screens:
                if not (dest / f"{label}.png").is_file():
                    raise ValueError(f"missing capture {label}")
            if args.flow:
                check_water_menu(water_rgb(dest / (name+"-setting.png")), creative=True, flow=True)
            trace = (dest / f"{name}.log").read_bytes()
            check_preview(trace.decode(errors="replace"), preview or renderer)
            if preview:
                recalled, generated = recall_counts(trace.decode())
                if not recalled and (name == "foundry" or name == "cutters" and preview in ("bank", "batch", "initial")):
                    raise ValueError("no mesh reuse during equipment operation")
                print(name, "recalled", recalled, "of", generated, flush=True)
            usage = lava_reuse(trace.decode(errors="replace"), args.lava_reuse)
            if usage:
                print(name, "recalled, generated, peak mesh B, final history B", *usage, flush=True)
            if trace.splitlines().count(b"FC LAVA BOUNDS") != int(args.lava_bounds):
                raise ValueError("wrong lighting bounds")
            if trace.splitlines().count(b"FC LAVA LIGHT") != int(args.lava_light):
                raise ValueError("wrong lava lighting mode")
            if trace.splitlines().count(b"FC EDIT PREFIX") != int(expect_prefix):
                raise ValueError("unexpected edit copy policy")
            if (b"FC EDIT AUTO" in trace) != (edit_ms == "auto"):
                raise ValueError("unexpected edit scheduler")
            if (b"FC DENSE WORDS" in trace) != early:
                raise ValueError("unexpected dense allocation policy")
            if isolated and (root / "FARCRAFT_DEV").exists():
                raise ValueError("preview accessed the normal save directory")
            if b"FC EXIT" not in trace:
                raise ValueError(f"no clean exit in {name}")
            if args.time_play:
                from play_timing import save_play
                save_play(dest, name, trace, preview or renderer, digest)
            elif b"FC INTERVALS " in trace:
                raise ValueError("unexpected timing instrumentation")
            print(name, "ok", flush=True)

        if groups & water_tests:
            places = ["east", "west", "tank", "coast"] if "water_menu" in groups else []
            if "water_cascade" in groups:
                places.extend(("cascade-basic", "cascade"))
            for variant in places:
                name = "water-" + variant
                place = variant.removesuffix("-basic")
                control = variant == "cascade-basic"
                root = Path(tmp) / name / "PSP"
                base = root / save_folder
                base.mkdir(parents=True)
                first, second = base / "C.FCS", base / "D.FCS"
                probe = ["cargo", "run", "--quiet", "--release", "--locked", "--manifest-path",
                         str(ROOT / "engine/Cargo.toml"), "--example", "shallows", "--", place, first]
                subprocess.run(probe, cwd=ROOT, check=True)
                original = first.read_bytes()
                shots = dest / name
                shots.mkdir()
                # Basic -> flow -> basic without moving the player. Hold SELECT
                # on the first toggle, then tap it once to switch back.
                keys = [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN), (4, DOWN),
                        (4.3, 32), (4.6, CROSS), (4.9, CROSS), (8.4, START),
                        (8.78, START), (9.08, DOWN), (9.38, DOWN), (9.72, SELECT, .35),
                        (10.32, START), (14.42, START), (14.72, DOWN), (15.02, DOWN),
                        (15.32, SELECT), (15.62, START), (15.92, START), (16.22, DOWN),
                        (16.52, DOWN), (16.82, DOWN), (17.12, CROSS), (17.72, START),
                        (18.02, START), (18.32, UP), (18.62, CROSS)]
                if control:
                    keys = [key for key in keys if key[1] != SELECT]
                run(name, keys,
                    [(8.66, name+"/before"), (9.64, name+"/basic"), (10.22, name+"/flow"),
                     *((10.4+i/20, f"{name}/{i:03}") for i in range(80)),
                     (15.24, name+"/held"), (15.54, name+"/off"), (15.84, name+"/after")], 20)
                if first.read_bytes() != original or set(base.glob("*.FCS")) != {first, second}:
                    raise ValueError("water settings changed the wrong generation")
                ticks = struct.unpack_from("<I", second.read_bytes(), 60)[0] - struct.unpack_from("<I", original, 60)[0]
                if not 260 <= ticks <= 290:
                    raise ValueError("unexpected play time while changing the water setting")
                idle = Path(tmp) / "idle.bin"
                idle.write_bytes(bytes(ticks))
                subprocess.run([*probe, second, idle], cwd=ROOT, check=True)
                if not control:
                    if place == "cascade":
                        reference = Path(tmp) / "water-cascade-basic/PSP" / save_folder / "D.FCS"
                        if reference.read_bytes() != second.read_bytes():
                            raise ValueError("waterfall saves differ between display options")
                    verify_water_switch(dest, place)
            root = Path(tmp) / "PSP"
        light_features = ["--features", lava_feature] if args.lava_light else []
        if "bucket" in groups:
            probe = ["cargo", "run", "--quiet", "--release", "--locked", "--manifest-path",
                     str(ROOT / "engine/Cargo.toml"), *light_features, "--example", "bucket", "--"]
            for liquid in ((args.liquid,) if args.liquid else ("water", "lava")):
                root = Path(tmp) / liquid / "PSP"
                base = root / save_folder
                base.mkdir(parents=True)
                first, second = base / "C.FCS", base / "D.FCS"
                original = Path(tmp) / f"{liquid}.fcs"
                subprocess.run([*probe, liquid, original], cwd=ROOT, check=True)
                first.write_bytes(original.read_bytes())
                for step, source, target in (("fill", first, second), ("pour", second, first)):
                    before = source.read_bytes()
                    name = f"{liquid}-{step}"
                    actions = [(9.25, R, .6)]
                    shots = [(8.8, name+"-before"), (12.6, name+"-end"), (14.6, name+"-save")]
                    if step == "fill":
                        # MEADOW > UP wraps to the empty bucket. Spend 3 ALLOY,
                        # assign it and hold R for more than three repeat periods.
                        actions = [(8.95, 1), (9.35, UP), (9.75, START), (10.15, CROSS), (10.85, R, .6)]
                        shots += [(9.6, name+"-recipe"), (9.98, name+"-crafted"), (10.62, name+"-aim")]
                    shots += [(8.71+i/20, f"{name}-{i:03}") for i in range(80)]
                    run(name, [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN), (4, DOWN),
                               (4.3, 32), (4.6, CROSS), (4.9, CROSS), (8.4, START), *actions,
                               (13, START), (13.3, DOWN), (13.6, DOWN), (13.9, DOWN), (14.2, CROSS),
                               (14.8, START), (15.1, START), (15.4, UP), (15.7, CROSS)],
                        sorted(shots), 17)
                    if source.read_bytes() != before or set(base.glob("*.FCS")) != {first, second}:
                        raise ValueError("bucket test changed the wrong generation")
                    subprocess.run([*probe, liquid, original, second, *([target] if step == "pour" else [])],
                                   cwd=ROOT, check=True)
                wet, dry, loaded, restored = [
                    (dest / f"{liquid}-{state}.png").read_bytes()
                    for state in ("fill-aim", "fill-end", "pour-before", "pour-end")]
                if liquid == "roof-lava":
                    check_roof_lava(water_rgb(dest / "roof-lava-fill-aim.png"),
                                    water_rgb(dest / "roof-lava-fill-end.png"), args.lava_light,
                                    variant=args.lava_reuse)
                moving = args.flow and liquid == "water"
                if moving:
                    check_returned_water(water_rgb(dest / "water-fill-aim.png"),
                                         water_rgb(dest / "water-pour-end.png"))
                if args.lava_reuse in ("current", "streams", "falls"):
                    verify_lava_cycle(dest, wet, restored, dry, liquid=liquid, falls=args.lava_reuse == "falls")
                    moving = True
                if wet == dry or loaded != dry or (not moving and restored != wet):
                    raise ValueError(f"{liquid} channel or bucket did not round trip")
            root = Path(tmp) / "PSP"
        for name in ("bend", "elbow", "bottleneck", "crowd"):
            if name not in groups:
                continue
            root = Path(tmp) / name / "PSP"
            base = root / save_folder
            base.mkdir(parents=True)
            probe = ["cargo", "run", "--quiet", "--release", "--locked", "--manifest-path",
                     str(ROOT / "engine/Cargo.toml"), "--example",
                     "bottleneck" if name in ("bottleneck", "crowd") else "shallows", "--", name]
            first, second = base / "C.FCS", base / "D.FCS"
            subprocess.run([*probe, first], cwd=ROOT, check=True)
            original = first.read_bytes()
            start = 8.41 if name == "crowd" else 8.71
            shots = [(start + i / 20, f"{name}-{i:03}") for i in range(80)]
            run(name, [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN), (4, DOWN),
                       (4.3, 32), (4.6, CROSS), (4.9, CROSS), (8.4, START),
                       *([(11.4, UP)] if name == "bottleneck" else []),
                       (13, START), (13.3, DOWN), (13.6, DOWN), (13.9, DOWN), (14.2, CROSS),
                       (14.8, START), (15.1, START), (15.4, UP), (15.7, CROSS)], shots, 17)
            if first.read_bytes() != original or set(base.glob("*.FCS")) != {first, second}:
                raise ValueError(f"{name} save wrote outside its alternate generation")
            subprocess.run([*probe, first, second, dest / f"{name}.txt"], cwd=ROOT, check=True)
            if name == "bend" and not isolated and shutil.which("ffmpeg"):
                check_bend_bank(bank_frames(dest, "bend-%03d.png"))
            root = Path(tmp) / "PSP"
        if "refill" in groups:
            root = Path(tmp) / "refill/PSP"
            base = root / save_folder
            base.mkdir(parents=True)
            probe = ["cargo", "run", "--quiet", "--release", "--locked", "--manifest-path",
                     str(ROOT / "engine/Cargo.toml"), "--example", "shallows", "--", "refill"]
            first, second = base / "C.FCS", base / "D.FCS"
            original = Path(tmp) / "channel.fcs"
            subprocess.run([*probe, original], cwd=ROOT, check=True)
            first.write_bytes(original.read_bytes())
            for name, action, source, target in (("drain", (9.25, L, .5), first, second),
                                                 ("refill", (9.25, R), second, first)):
                before = source.read_bytes()
                shots = [(8.9, name+"-before"), (9.55, name+"-action"),
                         (10.5, name+"-after"), (12.6, name+"-end"), (14.6, name+"-save")]
                shots += [(8.71+i/20, f"{name}-{i:03}") for i in range(80)]
                run(name, [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN), (4, DOWN),
                           (4.3, 32), (4.6, CROSS), (4.9, CROSS), (8.4, START), action,
                           (13, START), (13.3, DOWN), (13.6, DOWN), (13.9, DOWN), (14.2, CROSS),
                           (14.8, START), (15.1, START), (15.4, UP), (15.7, CROSS)],
                    sorted(shots), 17)
                if source.read_bytes() != before or set(base.glob("*.FCS")) != {first, second}:
                    raise ValueError("channel save wrote outside its alternate generation")
                subprocess.run([*probe, original, "--generations", second,
                                *([target] if name == "refill" else [])], cwd=ROOT, check=True)
            wet, dry, loaded, restored = [
                (dest / (name+".png")).read_bytes()
                for name in ("drain-before", "drain-end", "refill-before", "refill-end")]
            if args.flow:
                check_returned_water(water_rgb(dest / "drain-before.png"), water_rgb(dest / "refill-end.png"))
            if wet == dry or loaded != dry or (not args.flow and restored != wet):
                raise ValueError("loaded channel or refill differs from the original view")
            root = Path(tmp) / "PSP"
        for location in ("archive", "workshop"):
            if location not in groups:
                continue
            root = Path(tmp) / location / "PSP"
            base = root / save_folder
            base.mkdir(parents=True)
            a, b = base / "A.FCS", base / "B.FCS"
            probe = ["cargo", "run", "--quiet", "--release", "--locked", "--manifest-path",
                     str(ROOT / "engine/Cargo.toml"), "--example",
                     "landmarks" if location == "archive" else "lamp_room", "--", str(a)]
            subprocess.run(probe, cwd=ROOT, check=True)
            build = [(9.9, R)] if location == "archive" else [(9.9, L), (10.4, L)]
            snapshots = [(9, f"{location}-load"), (9.7, f"{location}-before"),
                         (10.75, f"{location}-after"), (13.6, f"{location}-saved")]
            if args.edit_frames:
                from play_timing import EDIT_TIMES
                for i, (when, _) in enumerate(build):
                    for ms in EDIT_TIMES:
                        snapshots.append((round(when + ms / 1000, 4), f"{location}-edit-{i}-{ms:+04d}"))
            run(location, [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN), (4, DOWN),
                            (4.3, CROSS), (4.6, CROSS), (9.2, START), *build, (10.9, START),
                            (11.2, DOWN), (11.5, DOWN), (11.8, DOWN), (12.1, CROSS),
                            (13.9, START), (14.2, START), (14.5, UP), (14.8, CROSS)],
                sorted(snapshots), 17)
            if (dest / f"{location}-before.png").read_bytes() == (dest / f"{location}-after.png").read_bytes():
                raise ValueError(f"no visual response to building at {location}")
            subprocess.run(probe + [str(b)], cwd=ROOT, check=True)
            root = Path(tmp) / "PSP"
        if "ride" in groups:
            root = Path(tmp) / "ride/PSP"
            base = root / save_folder
            base.mkdir(parents=True)
            a, b = base / "A.FCS", base / "B.FCS"
            probe = ["cargo", "run", "--quiet", "--release", "--locked", "--manifest-path",
                     str(ROOT / "engine/Cargo.toml"), "--example", "ride", "--", str(a)]
            subprocess.run(probe, cwd=ROOT, check=True)
            first = a.read_bytes()
            load = [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN), (4, DOWN),
                    (4.3, CROSS), (4.6, CROSS), (8.4, START)]
            def finish(t):
                return [(t, START), (t+.3, DOWN), (t+.6, DOWN), (t+.9, DOWN), (t+1.2, CROSS),
                        (t+1.8, START), (t+2.1, START), (t+2.4, UP), (t+2.7, CROSS)]
            run("ride", load + [(8.8, UP), (9.2, 4096 | 8192, .45)] + finish(11.8),
                [(8.7, "platform"), (9.1, "cart-seat"), (11.6, "ride-look"),
                 (11.95, "ride-guide"), (13.4, "ride-save")], 16)
            subprocess.run(probe + [str(b)], cwd=ROOT, check=True)
            if a.read_bytes() != first:
                raise ValueError("lost the previous cart save")
            seated = b.read_bytes()
            run("ride-reload", load + [(8.9, UP)] + finish(9.6),
                [(8.7, "ride-resumed"), (9.4, "on-foot"), (11.15, "platform-save")], 14)
            subprocess.run(probe + [str(b), str(a)], cwd=ROOT, check=True)
            if b.read_bytes() != seated:
                raise ValueError("seated save was overwritten")
            # Give an isolated copy a newer, checksummed generation whose
            # camera is one metre away from its occupied seat.
            root = Path(tmp) / "ride-recovery/PSP"
            backup = root / save_folder
            backup.mkdir(parents=True)
            detached = bytearray(seated)
            struct.pack_into("<I", detached, 8, 3)
            x, = struct.unpack_from("<f", detached, 24)
            struct.pack_into("<f", detached, 24, x + 1 if x < 15 else x - 1)
            struct.pack_into("<I", detached, len(detached) - 4, zlib.crc32(detached[:-4]))
            newer, older = backup / "A.FCS", backup / "B.FCS"
            newer.write_bytes(detached)
            older.write_bytes(seated)
            run("ride-recovery", load + [(9.6, START), (9.9, UP), (10.2, CROSS)],
                [(8.1, "ride-warning"), (8.7, "ride-recovered")], 12)
            if newer.read_bytes() != detached or older.read_bytes() != seated:
                raise ValueError("recovery changed an input generation")
            if (dest / "ride-recovered.png").read_bytes() != (dest / "ride-resumed.png").read_bytes():
                raise ValueError("recovered seat differs from clean reload")
            root = Path(tmp) / "PSP"
        if args.tower_pack or groups & {"den", "unload", "rack", "machine", "quarry", "quarry_place"}:
            # build.sh can relink the same example with poll-depots while
            # PPSSPP is running. Keep the event-driven oracle independent.
            target = ROOT / ("engine/target/demo-lava" if args.lava_light else "engine/target/demo-events")
            subprocess.run(["cargo", "build", "--release", "--locked", "--manifest-path",
                            str(ROOT / "engine/Cargo.toml"), "--target-dir", target,
                            *light_features, "--example", "foundry"], cwd=ROOT, check=True)
            probe = target / "release/examples/foundry"
        quarry_cases = ["quarry"] if "quarry" in groups else []
        if "quarry_place" in groups:
            quarry_cases.extend(("gap", "top"))
        for case in quarry_cases:
            label = "quarry" if case == "quarry" else f"quarry-{case}"
            root = Path(tmp) / label / "PSP"
            base = root / save_folder
            base.mkdir(parents=True)
            a, b = base / "A.FCS", base / "B.FCS"
            command = [probe, "--quarry", a]
            subprocess.run(command, check=True)
            shots = [(9.71 + i/30, f"{label}-{i:03}") for i in range(120)]
            if case == "quarry":
                action = [(10.1, L, 3.3)]
            else:
                # Left selects the 999 recovered blocks. Aim below or above
                # the changing surface, then try to recover the placed stone.
                action = [(9.74, 128), (10.45 if case == "gap" else 10.55, R), (12.2, L, .8)]
            pause = 14 - int(args.quarry_early_pause) / 60
            if args.quarry_early_pause:
                print("quarry early pause for tick alignment", flush=True)
            run(label, [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN), (4, DOWN),
                (4.3, CROSS), (4.6, CROSS), (9.4, START), *action,
                (pause, START), (14.3, DOWN), (14.6, DOWN), (14.9, DOWN), (15.2, CROSS),
                (16, START), (16.3, START), (16.6, UP), (16.9, CROSS)],
                shots + [(15.7, f"{label}-save")], 20)
            check = [*command, b]
            if case != "quarry":
                check.append(case)
            subprocess.run(check, check=True)
            verify_quarry(dest, label, expect_prefix, lava_light=args.lava_light,
                          variant=args.lava_reuse)
            if args.time_play:
                from play_timing import read_play, quarry_delays
                rows, _ = read_play(dest, "quarry")
                reference = None
                if args.quarry_reference:
                    reference, meta = read_play(args.quarry_reference, "quarry")
                    trace = (args.quarry_reference / "quarry.log").read_text()
                    if meta["renderer"] != "stable" or "FC LAVA LIGHT" in trace:
                        raise ValueError("expected stable quarry without lava lighting")
                if args.quarry_aligned:
                    from play_timing import quarry_tail
                    aligned, info = read_play(args.quarry_aligned, "quarry")
                    if info["sha256"] != digest:
                        raise ValueError("wrong PBP for early-pause comparison")
                    delayed = quarry_tail(rows, aligned, reference)
                else:
                    delayed = quarry_delays(rows, reference)
                print("quarry delayed swaps", len(delayed), "of", len(rows), flush=True)
                if expect_prefix and delayed:
                    raise ValueError(f"delayed mesh at tick {delayed[0]}")
        if quarry_cases:
            root = Path(tmp) / "PSP"
        if "rack" in groups:
            root = Path(tmp) / "rack" / "PSP"
            base = root / save_folder
            base.mkdir(parents=True)
            a, b = base / "A.FCS", base / "B.FCS"
            command = [probe, "--rack", a]
            subprocess.run(command, check=True)
            # Face successively higher chests. In the transfer panel
            # TRIANGLE selects the limit and each shoulder changes it by 10.
            buttons = [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN),
                       (4, DOWN), (4.3, CROSS), (4.6, CROSS), (9.4, START),
                       (10.45, 1), (10.75, 4096), (11.05, L), (11.35, L), (11.65, L),
                       (11.95, L), (12.25, L), (12.55, CROSS), (13.05, 8192),
                       (13.35, 4096, 40/60), (14.45, 1), (14.75, R), (15.05, R),
                       (15.35, R), (15.65, CROSS), (16.55, 8192),
                       (16.85, 4096, 40/60), (17.95, 1), (18.25, 4096),
                       (18.55, CROSS), (19.05, 8192),
                       (21, START), (21.3, DOWN), (21.6, DOWN), (21.9, DOWN),
                       (22.2, CROSS), (23, START), (23.3, START), (23.6, UP), (23.9, CROSS)]
            shots = [(t, f"rack-{stage}") for t, stage in [
                (10, "low"), (12.44, "low-plan"), (12.83, "low-done"),
                (14.32, "mid"), (15.55, "mid-plan"), (16, "mid-done"),
                (17.82, "high"), (18.44, "high-plan"), (18.82, "high-done"),
                (20.8, "running"), (22.7, "save")]]
            shots += [(9.61 + i / 15, f"rack-{i:03}") for i in range(171)]
            run("rack", buttons, sorted(shots), 26)
            subprocess.run([*command, b], check=True)
            verify_rack(dest)
            root = Path(tmp) / "PSP"
        if "unload" in groups:
            for index in range(3):
                label = f"unload-{index}"
                root = Path(tmp) / label / "PSP"
                base = root / save_folder
                base.mkdir(parents=True)
                a, b = base / "A.FCS", base / "B.FCS"
                command = [probe, "--unload", str(index), a]
                subprocess.run(command, check=True)
                run(label, [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN), (4, DOWN),
                    (4.3, CROSS), (4.6, CROSS), (9.4, START),
                    (10.45, UP, .3), (14.45, UP),
                    (21.4, START), (21.7, DOWN), (22, DOWN), (22.3, DOWN),
                    (22.6, CROSS), (23.4, START), (23.7, START), (24, UP), (24.3, CROSS)],
                    [(t, f"{label}-{stage}") for t, stage in
                     [(10, "full"), (10.9, "restart"), (14.8, "retry"), (21.2, "end"), (23.1, "save")]], 27)
                subprocess.run([*command, b], check=True)
            root = Path(tmp) / "PSP"
        if args.tower_pack or groups & {"den", "machine"}:
            cases = []
            inputs = {}
            scenarios = []
            if args.tower_pack:
                scenarios = [("cutters", ""), ("den", "live"), ("den", "stop")]
            if "den" in groups:
                scenarios.extend(("den", k) for k in ("live", "stop", "lamp", "wall"))
            if "machine" in groups:
                scenarios.extend(("machine", k) for k in ("jam", "off", "block", "crop", "run"))
            for kind, case in scenarios:
                label = f"{kind}-{case}" if case else kind
                stick = root if args.tower_pack else Path(tmp) / label / "PSP"
                base = stick / save_folder
                base.mkdir(parents=True, exist_ok=True)
                index = len(cases) if args.tower_pack else 0
                key = "ACE"[index]
                a, b = base / f"{key}.FCS", base / ("BDF"[index] + ".FCS")
                flag = {"cutters": "--cutters", "den": "--inspect-den", "machine": "--machine"}[kind]
                command = [probe, flag] + ([case] if case else [])
                subprocess.run([*command, a], check=True)
                inputs[key] = a.read_bytes()
                cases.append((kind, case, label, stick, index, command, a, b))
            for kind, case, label, root, index, command, a, b in cases:
                load = [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN), (4, DOWN)]
                if index:
                    load += [(4.3, 32 if index == 1 else 128), (4.6, CROSS), (4.9, CROSS)]
                else:
                    load += [(4.3, CROSS), (4.6, CROSS)]
                stop = 21.4 if kind == "den" else 14
                shots = [(10.6, f"{label}-start"), ((9.4+stop)/2, f"{label}-middle"), (stop-.3, f"{label}-end")]
                if kind == "machine" and case == "run":
                    shots += [(11 + i/20, f"{label}-cycle-{i}") for i in range(8)]
                    shots.sort()
                run(label, load + [(9.4, START), (stop, START), (stop+.3, DOWN), (stop+.6, DOWN),
                    (stop+.9, DOWN), (stop+1.2, CROSS), (stop+2, START), (stop+2.3, START),
                    (stop+2.6, UP), (stop+2.9, CROSS)],
                    shots + [(stop+1.7, f"{label}-save")], int(stop)+6)
                subprocess.run([*command, a, b], check=True)
                if kind == "den":
                    verify_den(dest, case)
                elif kind == "machine":
                    verify_machine(dest, case, shots)
            if args.tower_pack:
                if any((root / save_folder / f"{k}.FCS").read_bytes() != data for k, data in inputs.items()):
                    raise ValueError("tower source generation changed")
                archive = ROOT / "build" / f"tower-{preview or renderer}-{dest.name}.zip"
                export_tower(archive, save_folder, inputs, digest)
                print(archive, flush=True)
            root = Path(tmp) / "PSP"
        if "sorting" in groups:
            build = ["cargo", "build", "--release", "--locked", "--manifest-path",
                     str(ROOT / "engine/Cargo.toml"), "--example", "sorting"]
            if os.environ.get("FC_DEPOT_POLICY") == "poll":
                build += ["--features", "poll-depots"]
            subprocess.run(build, cwd=ROOT, check=True)
            probe = ROOT / "engine/target/release/examples/sorting"
            load = [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN),
                    (4, DOWN), (4.3, CROSS), (4.6, CROSS), (9.4, START)]

            def save_sort(t):
                return [(t, START), (t+.3, DOWN), (t+.6, DOWN), (t+.9, DOWN), (t+1.2, CROSS),
                        (t+2, START), (t+2.3, START), (t+2.6, UP), (t+2.9, CROSS)]

            # Pause on a separate copy instead of pressing UP to determine
            # the simulation tick just before the route change.
            root = Path(tmp) / "sort-control" / "PSP"
            base = root / save_folder
            base.mkdir(parents=True)
            a, control = base / "A.FCS", base / "B.FCS"
            subprocess.run([probe, a], check=True)
            initial = a.read_bytes()
            run("sort-control", load + save_sort(11.4),
                [(11.2, "sort-control"), (13.1, "sort-time")], 16)
            subprocess.run([probe, a, control], check=True)
            root = Path(tmp) / "sorting" / "PSP"
            base = root / save_folder
            base.mkdir(parents=True)
            a, b = base / "A.FCS", base / "B.FCS"
            a.write_bytes(initial)
            run("sorting", load + [(11.4, UP)] + save_sort(19.4),
                [(11.2, "sort-before"), (11.8, "sort-changed"), (14.5, "sort-flow"),
                 (19.2, "sort-end"), (21.1, "sort-save")], 24)
            subprocess.run([probe, a, b, control], check=True)
            if (dest / "sort-control.png").read_bytes() != (dest / "sort-before.png").read_bytes():
                raise ValueError("different initial filter views")
            verify_sorter(dest)
            root = Path(tmp) / "PSP"
        if "kiln" in groups:
            subprocess.run(["cargo", "build", "--release", "--locked", "--manifest-path",
                            str(ROOT / "engine/Cargo.toml"), "--example", "kiln"], cwd=ROOT, check=True)
            probe = ROOT / "engine/target/release/examples/kiln"
            for case in ("run", "full", "empty"):
                root = Path(tmp) / f"kiln-{case}" / "PSP"
                base = root / save_folder
                base.mkdir(parents=True)
                a, b = base / "A.FCS", base / "B.FCS"
                subprocess.run([probe, case, a], check=True)
                run(f"kiln-{case}", [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN),
                    (4, DOWN), (4.3, CROSS), (4.6, CROSS), (9.4, START),
                    (15.4, START), (15.7, DOWN), (16, DOWN), (16.3, DOWN), (16.6, CROSS),
                    (17.4, START), (17.7, START), (18, UP), (18.3, CROSS)],
                    [(t, f"kiln-{case}-{label}") for t, label in
                     [(10.4, "start"), (11.6, "first"), (13.6, "second"),
                      (15.2, "end"), (17.1, "save")]], 21)
                subprocess.run([probe, case, a, b], check=True)
                verify_kiln(dest, case)
            root = Path(tmp) / "PSP"
        if "warehouse" in groups:
            root = Path(tmp) / "warehouse" / "PSP"
            base = root / save_folder
            base.mkdir(parents=True)
            a, b = base / "A.FCS", base / "B.FCS"
            probe = ["cargo", "run", "--quiet", "--locked", "--release",
                     "--manifest-path", str(ROOT / "engine/Cargo.toml"),
                     "--example", "warehouse"]
            if os.environ.get("FC_DEPOT_POLICY") == "poll":
                probe += ["--features", "poll-depots"]
            probe += ["--", str(a)]
            subprocess.run(probe, cwd=ROOT, check=True)
            run("warehouse", [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN),
                (4, DOWN), (4.3, CROSS), (4.6, CROSS), (9.4, START),
                (19.4, START), (19.7, DOWN), (20, DOWN), (20.3, DOWN), (20.6, CROSS),
                (21.5, START), (21.8, START), (22.1, UP), (22.4, CROSS)],
                [(9.1, "warehouse-load"), (10.9, "warehouse-start"), (14.4, "warehouse-half"),
                 (19.2, "warehouse-end"), (21.3, "warehouse-save")], 25)
            subprocess.run(probe + [str(b)], cwd=ROOT, check=True)
            root = Path(tmp) / "PSP"
        if "chest" in groups:
            subprocess.run(["cargo", "build", "--release", "--locked", "--manifest-path",
                            str(ROOT / "engine/Cargo.toml"), "--example", "chest"], cwd=ROOT, check=True)
            probe = ROOT / "engine/target/release/examples/chest"
            load = [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN),
                    (4, DOWN), (4.3, CROSS), (4.6, CROSS), (8.4, START)]

            def finish(t):
                return [(t, START), (t+.3, DOWN), (t+.6, DOWN), (t+.9, DOWN), (t+1.2, CROSS),
                        (t+2, START), (t+2.3, START), (t+2.6, UP), (t+2.9, CROSS)]

            for case in ("stock", "kiln"):
                root = Path(tmp) / case / "PSP"
                base = root / save_folder
                base.mkdir(parents=True)
                a, b = base / "A.FCS", base / "B.FCS"
                subprocess.run([probe, case, a], check=True)
                original = a.read_bytes()
                control = []
                if case == "kiln":
                    root = Path(tmp) / "timing" / "PSP"
                    timing = root / save_folder
                    timing.mkdir(parents=True)
                    (timing / "A.FCS").write_bytes(original)
                    run("chest-control", load + finish(9.4), [(11.1, "chest-control")], 14)
                    if (timing / "A.FCS").read_bytes() != original:
                        raise ValueError("timing control overwrote source")
                    control = [timing / "B.FCS"]
                    root = base.parent
                buttons = load + [(9.4, 1), (9.9, 4096), (10.4, CROSS, .28)]
                if case == "stock":
                    run("chest-stock", buttons + [(10.9, CROSS), (11.4, UP), (11.8, R),
                        (12.2, 32), (12.7, CROSS, .28), (13.3, 32768), (13.8, 8192)] + finish(15),
                        [(9.1, "chest-aim"), (9.65, "chest-one"), (10.2, "chest-take"),
                         (10.8, "chest-full"), (11.2, "chest-denied"), (12.5, "chest-store"),
                         (13.1, "chest-after"), (13.6, "chest-pack"), (14.4, "chest-back"),
                         (16.8, "chest-save")], 20)
                    check_transfer_feedback(dest)
                else:
                    run("chest-kiln", buttons + [(10.9, 8192)] + finish(15.5),
                        [(10.2, "chest-batch"), (10.8, "chest-empty"), (15.2, "chest-cooking"),
                         (17.3, "chest-mid")], 20)
                if a.read_bytes() != original:
                    raise ValueError("first generation changed")
                subprocess.run([probe, case, a, b, *control], check=True)
                if case == "kiln":
                    mid = b.read_bytes()
                    run("chest-resume", load + finish(14.1),
                        [(8.1, "chest-restored"), (13.8, "chest-done"), (15.9, "chest-final")], 19)
                    if b.read_bytes() != mid:
                        raise ValueError("mid-process save overwritten")
                    subprocess.run([probe, case, a, b, *control, a], check=True)
            root = Path(tmp) / "PSP"
        if groups & {"density", "prefix"}:
            subprocess.run(["cargo", "build", "--release", "--locked", "--manifest-path",
                            str(ROOT / "engine/Cargo.toml"), "--example", "mesh_pressure"], cwd=ROOT, check=True)
            probe = ROOT / "engine/target/release/examples/mesh_pressure"
            cases = [(175, ""), (192, ""), (224, ""), (224, "vary"), (224, "scatter")]
            if "density" not in groups:
                cases = []
            elif early:
                # The 256-block island retains the original scattered
                # lower layers and adds 32 identical blocks per chunk.
                cases.append((256, "scatter"))
            if "prefix" in groups:
                cases.append((224, "prefix"))
            for n, variant in cases:
                name = f"dense{n}" + {"": "", "vary": "-unique", "scatter": "-scatter", "prefix": "-prefix"}[variant]
                root = Path(tmp) / name / "PSP"
                base = root / save_folder
                base.mkdir(parents=True)
                initial = base / "A.FCS"
                subprocess.check_output([probe, initial, str(n), "--shared", *(["--"+variant] if variant else [])])
                source = initial.read_bytes()
                run(name, [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN), (4, DOWN),
                           (4.3, CROSS), (4.6, CROSS), (14.7, UP), (15, CROSS), (16.4, START),
                           (17.1, START), (17.4, UP), (17.7, CROSS)],
                    [(14.5, name+"-loaded"), (16.1, name+"-saved"), (16.8, name+"-world")], 20)
                second = bytearray(source)
                struct.pack_into("<I", second, 8, 2)
                struct.pack_into("<I", second, len(second)-4, zlib.crc32(second[:-4]))
                if {f.name: f.read_bytes() for f in base.iterdir()} != {"A.FCS": source, "B.FCS": second}:
                    raise ValueError(f"data changed under mesh pressure at {n} blocks/chunk")
                if ffmpeg := shutil.which("ffmpeg"):
                    raw = subprocess.check_output([ffmpeg, "-v", "error", "-i", dest / f"{name}-world.png",
                                                   "-vf", "crop=480:272:0:0", "-pix_fmt", "rgb24",
                                                   "-f", "rawvideo", "-"])
                    allocation = os.environ.get("FC_MESH_ALLOC") or "spans"
                    sharing = early or allocation in ("shared", "windowed", "spans")
                    limited = (allocation == "grow" or (n == 192 and not sharing and allocation != "reserve")
                               or (n == 224 and not sharing)
                               or (variant == "scatter" and (n > 224 or not early))
                               or (variant == "vary" and allocation != "spans" and not early))
                    check_detail_warning(raw, limited)
                    print(name, "detail warning", limited, flush=True)
                else:
                    print("FFmpeg missing, skipping detail warning pixel checks", flush=True)

            builds = ["", "-varied"] if "density" in groups else []
            if builds and early:
                builds.append("-scatter")
            for suffix in builds:
                name = "dense-build"+suffix
                root = Path(tmp) / name / "PSP"
                base = root / save_folder
                base.mkdir(parents=True)
                initial = base / "A.FCS"
                subprocess.run([probe, "--build"+suffix, initial], check=True)
                run(name, [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN),
                                    (4, DOWN), (4.3, CROSS), (4.6, CROSS), (12, START),
                                    (12.6, R), (13.3, L), (14, R), (14.9, START),
                                    (15.2, DOWN), (15.5, DOWN), (15.8, DOWN), (16.1, CROSS),
                                    (17.6, DOWN), (17.9, CROSS), (18.2, CROSS),
                                    (26, START), (26.8, START), (27.1, UP), (27.4, CROSS)],
                    [(12.4, f"dense{suffix}-aim"), (13, f"dense{suffix}-placed"), (13.8, f"dense{suffix}-cleared"),
                     (14.6, f"dense{suffix}-again"), (26.5, f"dense{suffix}-reloaded")], 30)
                subprocess.run([probe, "--build"+suffix, initial, base / "B.FCS"], check=True)
                aim, placed, cleared, again, restored = [(dest / f"dense{suffix}-{stage}.png").read_bytes()
                                                        for stage in ("aim", "placed", "cleared", "again", "reloaded")]
                if aim == placed or aim != cleared or not placed == again == restored:
                    raise ValueError("dense construction changed after undo or reload")
            root = Path(tmp) / "PSP"
        def recover_copy(name, first, second, expected):
            nonlocal root
            root = Path(tmp) / name / "PSP"
            base = root / save_folder
            base.mkdir(parents=True)
            (base / "A.FCS").write_bytes(first)
            if second is None:
                (base / "B.FCS").mkdir()
            else:
                (base / "B.FCS").write_bytes(second)
            shots = [(8.2, name + "-backup"), (8.6, name + "-save-hint"),
                     (9.1, name + "-origin"), (9.65, name + "-destination"),
                     (10.2, name + "-copy")]
            run("recover-" + name,
                [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN), (4.0, DOWN),
                 (4.3, CROSS), (4.6, CROSS), (8.4, UP), (8.7, CROSS), (9.4, 32), (9.8, CROSS),
                 (10.5, START), (10.8, START), (11.1, UP), (11.4, CROSS)], shots, 13)
            actual = {file.name: file.read_bytes() if file.is_file() else None for file in base.iterdir()}
            if actual != expected or second is None and list((base / "B.FCS").iterdir()):
                raise ValueError(f"unexpected data after {name} recovery")
            return [(dest / f"{tag}.png").read_bytes() for _, tag in shots]

        if "wagon_backup" in groups:
            # The newer generation is structurally sound but holds 65 items.
            paths = [Path(tmp) / f"wagon-{n}.fcs" for n in ("first", "bad", "repaired")]
            subprocess.run(["cargo", "run", "--quiet", "--release", "--locked", "--manifest-path",
                            str(ROOT / "engine/Cargo.toml"), "--example", "wagon", "--",
                            "--backup", *paths], cwd=ROOT, check=True)
            first, bad, repaired = [p.read_bytes() for p in paths]
            if (bad == repaired or bad[-4:] != struct.pack("<I", zlib.crc32(bad[:-4]))
                    or struct.unpack_from("<II", bad, 4) != (3, 2)):
                raise ValueError("expected a v3 wagon with an invalid count and a valid checksum")
            recover_copy("overloaded", first, bad, {
                "A.FCS": first, "B.FCS": repaired, "C.FCS": first})
            print("recovered 64 water pails, repaired and copied", len(first), "bytes", flush=True)
            root = Path(tmp) / "PSP"
        if "bucket_backup" in groups:
            # The restore and copy actions stay in the pause menu. Every byte
            # except sequence and CRC must come from the surviving generation.
            older, newer = Path(tmp) / "before.fcs", Path(tmp) / "after.fcs"
            subprocess.run(["cargo", "run", "--quiet", "--release", "--locked", "--manifest-path",
                            str(ROOT / "engine/Cargo.toml"), "--example", "bucket", "--",
                            "lava", "--backup", older, newer], cwd=ROOT, check=True)
            old, full = older.read_bytes(), newer.read_bytes()
            if (struct.unpack_from("<II", old, 4), struct.unpack_from("<II", full, 4)) != ((2, 1), (3, 2)):
                raise ValueError("expected a transition from an empty pack to a filled lava bucket")

            def stamp(data, sequence, version):
                result = bytearray(data)
                struct.pack_into("<II", result, 4, version, sequence)
                struct.pack_into("<I", result, len(result)-4, zlib.crc32(result[:-4]))
                return bytes(result)

            unknown = stamp(full, 3, 4)
            old_copy = recover_copy("lost-bucket", old, full[:-11], {
                "A.FCS": old, "B.FCS": stamp(old, 2, 2), "C.FCS": old})
            full_copy = recover_copy("kept-bucket", old[:-11], full, {
                "A.FCS": stamp(full, 3, 3), "B.FCS": full, "C.FCS": stamp(full, 1, 3)})
            protected = recover_copy("protected-bucket", unknown, full, {
                "A.FCS": unknown, "B.FCS": full, "C.FCS": stamp(full, 1, 3)})
            if (old_copy[0] == full_copy[0] or full_copy[1] == protected[1]
                    or full_copy[3:] != protected[3:] or protected[3] == protected[4]):
                raise ValueError("bucket restore did not distinguish inventory or protection")
            print("mixed v2/v3 recovery, v4 protection and all three copies verified", flush=True)
            root = Path(tmp) / "PSP"
        if "recovery" in groups:
            # Copy out a valid v2 island without resuming its clock. A bad
            # generation may be repaired only when its version is known.
            fixture = Path(tmp) / "source.fcs"
            subprocess.run(["cargo", "run", "--quiet", "--release", "--locked", "--manifest-path",
                            str(ROOT / "engine/Cargo.toml"), "--example", "kit", "--", fixture],
                           cwd=ROOT, check=True)
            source = fixture.read_bytes()
            future = bytearray(source)
            struct.pack_into("<I", future, 4, 4)
            struct.pack_into("<I", future, len(future)-4, zlib.crc32(future[:-4]))
            repaired = bytearray(source)
            struct.pack_into("<I", repaired, 8, 2)
            struct.pack_into("<I", repaired, len(repaired)-4, zlib.crc32(repaired[:-4]))
            captures = {}
            for name, first, second in (("future", future, source),
                                        ("partial", source, source[:7]),
                                        ("unreadable", source, None),
                                        ("repair", source, source[:-13])):
                expected = {"A.FCS": first, "B.FCS": repaired if name == "repair" else second, "C.FCS": source}
                captures[name] = recover_copy(name, first, second, expected)
            if captures["repair"][1] == captures["future"][1]:
                raise ValueError("the save prompt does not distinguish a protected source")
            if (not captures["future"] == captures["partial"] == captures["unreadable"]
                    or any(captures["repair"][j] == captures["future"][j] for j in (0, 2))
                    or captures["repair"][3:] != captures["future"][3:]
                    or captures["future"][3] == captures["future"][4]):
                raise ValueError("protection, repair or copy screens disagree")
            print("four recovered v2 worlds copied, only the known partial generation repaired", flush=True)
            root = Path(tmp) / "PSP"
        if "copies" in groups:
            root = Path(tmp) / "copies/PSP"
            base = root / save_folder
            base.mkdir(parents=True)
            slot = base / "A.FCS"
            subprocess.run(["cargo", "run", "--quiet", "--release", "--locked", "--manifest-path",
                            str(ROOT / "engine/Cargo.toml"), "--example", "kit", "--", str(slot)],
                           cwd=ROOT, check=True)
            source = slot.read_bytes()
            run("copies", [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN), (4, CROSS),
                           (4.6, 32), (5.1, CROSS), (5.7, 128), (6, CROSS), (6.4, CROSS),
                           (7, 32), (7.3, CROSS), (7.9, START), (8.2, START), (8.5, UP), (8.8, CROSS)],
                [(4.4, "save-warning"), (4.9, "empty-copy"), (5.5, "copied"),
                 (6.8, "busy-copy"), (7.7, "copy-saved")], 10)
            if slot.read_bytes() != source or (base / "B.FCS").exists():
                raise ValueError("occupied source changed without consent")
            a, b = [(base / name).read_bytes() for name in ("C.FCS", "D.FCS")]
            for seq, data in enumerate((a, b), 1):
                if (struct.unpack_from("<III", data, 4) != (2, seq, 7)
                        or zlib.crc32(data[:-4]) != int.from_bytes(data[-4:], "little")):
                    raise ValueError("bad generation in copy")
            if a[:8]+a[12:-4] != b[:8]+b[12:-4] or a == source:
                raise ValueError("copy did not retain current world")
            # Reload the edited survival island without advancing the simulation.
            # Wrap left from the first slot to the third. Both writes must go there.
            run("copy-loaded", [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN), (4, DOWN),
                                (4.3, CROSS), (4.6, CROSS), (8.4, UP), (8.7, 128), (9, CROSS),
                                (9.6, CROSS), (10.2, START), (10.5, START), (10.8, UP), (11.1, CROSS)],
                [(8.2, "copy-source"), (9.4, "copy-third"), (10, "copy-verified")], 13)
            expected = bytearray(source)
            struct.pack_into("<I", expected, 8, 2)
            struct.pack_into("<I", expected, len(expected) - 4, zlib.crc32(expected[:-4]))
            for i, value in enumerate((source, None, a, b, source, expected)):
                path = base / f"{'ABCDEF'[i]}.FCS"
                if (path.read_bytes() if path.exists() else None) != value:
                    raise ValueError(f"unexpected generation after reload and copy in {path.name}")
            print("all three slots match after copying a fresh and a loaded world", flush=True)
            # Two valid v2 records share a number. Cancel once, then choose
            # each side in its own directory and compare all files byte for byte.
            other = bytearray(source)
            other[60] ^= 1
            struct.pack_into("<I", other, len(other) - 4, zlib.crc32(other[:-4]))
            for key, selected, suffix in [(CROSS, source, ""), (R, other, "-second")]:
                root = Path(tmp) / f"conflict{suffix}/PSP"
                branch_dir = root / save_folder
                branch_dir.mkdir(parents=True)
                (branch_dir / "A.FCS").write_bytes(source)
                (branch_dir / "B.FCS").write_bytes(other)
                run(f"conflict{suffix}",
                    [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN), (4, DOWN),
                     (4.3, CROSS), (4.6, CROSS), (5.2, 32), (5.6, CROSS), (5.9, CROSS),
                     (6.5, key), (10.3, UP), (10.6, CROSS), (11, CROSS),
                     (11.5, 32), (11.8, CROSS), (12.4, START), (12.7, START),
                     (13, UP), (13.3, CROSS)],
                    [(5.4, "choice-cancel" + suffix), (6.3, "choose-file" + suffix),
                     (10.1, "same-generation" + suffix), (11.3, "origin-protected" + suffix),
                     (12.2, "branch-copy" + suffix)], 15)
                contents = {f.name: f.read_bytes() for f in branch_dir.iterdir()}
                if contents != {"A.FCS": source, "B.FCS": other, "C.FCS": selected}:
                    raise ValueError(f"failed to preserve and copy conflicting generations {key}")
            root = Path(tmp) / "PSP"
        if "race" in groups:
            probe = ["cargo", "run", "--quiet", "--release", "--locked", "--manifest-path",
                     str(ROOT / "engine/Cargo.toml"), "--example", "sprint", "--"]

            def save_flight(t):
                return [(t, START), (t+.3, DOWN), (t+.6, DOWN), (t+.9, DOWN), (t+1.2, CROSS),
                        (t+2, START), (t+2.3, START), (t+2.6, UP), (t+2.9, CROSS)]

            # At ground level the old run hits the cliff before 100 m.
            root = Path(tmp) / "impact/PSP"
            root.mkdir(parents=True)
            run("race-impact", [(2.8, START), (3.1, UP), (3.4, UP), (3.7, 4096, .32),
                                (4.1, R, 4.9)] + save_flight(9.2),
                [(4.5, "impact-start"), (8.9, "impact-stop")], 14)
            subprocess.run(probe + ["--impact", str(root / save_folder / "A.FCS")], cwd=ROOT, check=True)

            # Gain altitude in free flight using ordinary buttons before racing.
            root = Path(tmp) / "race/PSP"
            root.mkdir(parents=True)
            run("race", [(2.8, START), (3.1, DOWN), (3.4, CROSS), (3.7, R, 5),
                         (9, START), (9.3, UP), (9.6, UP), (9.9, 4096, .32),
                         (10.3, R, 4.9)] + save_flight(15.4),
                [(9.8, "race-menu"), (10.7, "race-start"), (15.1, "race-finish")], 20)
            subprocess.run(probe + ["--finish", str(root / save_folder / "A.FCS")], cwd=ROOT, check=True)
            root = Path(tmp) / "sprint/PSP"
            base = root / save_folder
            base.mkdir(parents=True)
            a, b = base / "A.FCS", base / "B.FCS"
            probe = probe + [str(a)]
            subprocess.run(probe, cwd=ROOT, check=True)
            load_race = [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN), (4, DOWN),
                         (4.3, CROSS), (4.6, CROSS)]
            run("race-resume", load_race + [(8.4, START), (15.9, START), (16.2, DOWN),
                                           (16.5, DOWN), (16.8, DOWN), (17.1, CROSS), (17.7, START),
                                           (18, START), (18.3, UP), (18.6, CROSS)],
                [(8.6, "burn-resumed"), (9.5, "burn-used"), (15.7, "sprint-finish"),
                 (17.5, "sprint-saved")], 20)
            subprocess.run(probe + [str(b)], cwd=ROOT, check=True)
            before = (a.read_bytes(), b.read_bytes())
            run("race-best", load_race + [(8.4, DOWN), (9.1, START), (9.8, START),
                                          (10.1, UP), (10.4, CROSS)],
                [(8.9, "sprint-best"), (9.6, "sprint-reloaded")], 12)
            if before != (a.read_bytes(), b.read_bytes()):
                raise ValueError("reloading a completed race changed its saves")
            root = Path(tmp) / "PSP"
        if args.natural_pack:
            inputs = {}
            directory = root / save_folder
            directory.mkdir(exist_ok=True)
            for name, slot in natural_slots.items():
                first = directory / ("ACE"[slot] + ".FCS")
                flag = [] if name == "natural_trap" else ["--" + name.replace("_", "-")]
                subprocess.run(["cargo", "run", "--quiet", "--release", "--locked", "--manifest-path",
                                str(ROOT / "engine/Cargo.toml"), "--example", "natural_trap", "--",
                                *flag, first], cwd=ROOT, check=True)
                inputs["ACE"[slot]] = first.read_bytes()
        for fixture, labels in (
            ("flooded_camp", ("flood-load", "lava-fall", "safe-bank", "flood-save")),
            ("lava_channel", ("channel-load", "channel-escape", "channel-bank", "channel-save")),
            ("lava_stairs", ("stairs-load", "stairs-escape", "stairs-bank", "stairs-save")),
            ("lava_basin", ("basin-load", "basin-escape", "basin-bank", "basin-save")),
            ("natural_trap", ("natural-load", "natural-falling", "natural-taken", "natural-save")),
            ("edge_sleep", ("sleep-load", "sleep-start", "sleep-end", "sleep-save")),
            ("edge_awake", ("awake-load", "awake-start", "awake-end", "awake-save")),
            ("deck_day", ("day-load", "day-water", "day-outlet", "day-saved")),
            ("deck_night", ("night-load", "night-water", "night-outlet", "night-saved")),
            ("current", ("current-load", "current-start", "current-end", "current-save")),
            ("dive", ("dive-load", "dive-start", "dive-end", "dive-save")),
            ("swim", ("swim-load", "swim-start", "swim-end", "swim-save")),
            ("rescue", ("rescue-load", "descent", "respawn", "rescue-save")),
            ("turnout", ("fork-load", "fork-north", "fork-back", "fork-saved")),
            ("passenger", ("seat-load", "seat-north", "seat-back", "seat-saved")),
            *((key, tuple(f"{key}-{tag}" for tag in ("load", "full", "replaced", "saved")))
              for key in ("wagon", "wagon_pail", "wagon_full")),
            ("yard", ("yard-load", "yard-falling", "yard-settled", "yard-saved")),
            ("fauna", ("herd-load", "herd-start", "herd-running", "herd-saved")),
            ("cutters", ("cutters-load", "cutters-start", "cutters-end", "cutters-save")),
            ("foundry", ("works-load", "tower", "works", "works-save")),
        ):
            if fixture not in groups:
                continue
            path = root / save_folder
            path.mkdir(exist_ok=True)
            steps = fixture == "lava_stairs"
            passenger = fixture == "passenger"
            example = "lava_channel" if steps else "turnout" if passenger else fixture
            if fixture.startswith("wagon_"):
                example = "wagon"
            slot = natural_slots[fixture] if args.natural_pack else 1
            first, second = (path / (s[slot] + ".FCS") for s in ("ACE", "BDF"))
            deck = fixture in ("deck_day", "deck_night")
            deck_probe = deck or fixture in ("edge_sleep", "edge_awake")
            if deck_probe:
                example = "natural_trap"
            if fixture == "cutters":
                example = "foundry"
            if fixture == "dive":
                example = "swim"
            probe = ["cargo", "run", "--quiet", "--release", "--locked", "--manifest-path",
                     str(ROOT / "engine/Cargo.toml"), "--example", example, "--",
                     *(["--stairs"] if steps else ["--passenger"] if passenger else []),
                     *(["--cutters"] if fixture == "cutters" else []),
                     *(["--" + fixture.removeprefix("wagon_")] if fixture.startswith("wagon_") else []),
                     *(["--" + fixture.replace("_", "-")] if deck_probe else []), str(first)]
            if not args.natural_pack:
                subprocess.run(probe, cwd=ROOT, check=True)
            flooded = fixture == "flooded_camp"
            end = 17.4 if flooded else 13.0
            shots = [(8.2, labels[0]), (8.7 if fixture == "yard" else 9, labels[1]), (end - .2, labels[2]), (end + 1.6, labels[3])]
            if fixture == "lava_channel":
                shots.append((9.6, "channel-wake"))
            if steps:
                shots.append((9.6, "stairs-wake"))
            if flooded:
                shots.append((13.3, "camp-covered"))
            actions = []
            if example == "turnout":
                prefix = "seat" if passenger else "fork"
                shots += [(10, f"{prefix}-east"), (11, f"{prefix}-north-again"), (12, f"{prefix}-east-again")]
            if deck:
                shots += [(9.3 + i / 30, f"{fixture}-{i:03}") for i in range(60)]
            if fixture == "current":
                shots += [(8.71 + i / 20, f"stream-{i:03}") for i in range(80)]
            if fixture == "natural_trap":
                actions = [(11.4, UP)]
                shots += [(9.25, "natural-landing"), (10.4, "natural-collected")]
            if fixture == "dive":
                actions = [(8.8, DOWN), (9.4, R, 2.0)]
                shots += [(9.9, "dive-deep"), (10.8, "dive-surface"), (11.3, "dive-hold"),
                          (12.1, "dive-sinking")]
            if fixture == "swim":
                actions = [(9.4, L | R, 3.8)]
                shots += [(9.9, "swim-deep"), (10.55, "swim-rise"), (11.4, "swim-surface")]
            if example == "wagon":
                # A loaded cart cannot be picked up. Unload it first, hold
                # L beyond the mining threshold, then replace it with R.
                actions = [(9.1, L), (9.7, UP), (10.4, L, .82), (11.8, R)]
                shots += [(9.5, fixture + "-protected"), (10.2, fixture + "-empty"), (11.5, fixture + "-track")]
                if fixture == "wagon_pail":
                    shots += [(8.8 + i / 20, f"freight-{i:03}") for i in range(80)]
            select_slot = [(4.3, 32 if slot == 1 else 128)] if slot else []
            run(fixture, [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN), (4, DOWN),
                          *select_slot, (4.6, CROSS), (4.9, CROSS), (8.4, START),
                          *actions, (end, START), (end + .3, DOWN), (end + .6, DOWN), (end + .9, DOWN),
                          (end + 1.2, CROSS), (end + 1.8, START), (end + 2.1, START),
                          (end + 2.4, UP), (end + 2.7, CROSS)], sorted(shots), int(end)+4)
            if deck:
                verify_deck(dest, fixture)
            if example == "turnout":
                check_turnout_frames(dest, prefix, passenger)
                north, east, north_again, east_again = [
                    (dest / f"{prefix}-{tag}.png").read_bytes()
                    for tag in ("north", "east", "north-again", "east-again")]
                if north == east or north != north_again or east != east_again:
                    raise ValueError("turnout guide did not repeat with the signal")
            if example == "wagon":
                full, protected, empty, track, replaced = [
                    (dest / f"{fixture}-{tag}.png").read_bytes()
                    for tag in ("full", "protected", "empty", "track", "replaced")]
                if fixture in ("wagon_pail", "wagon_full") and shutil.which("ffmpeg"):
                    strip = subprocess.check_output(
                        ["ffmpeg", "-v", "error", "-i", dest / f"{fixture}-full.png",
                         "-vf", "crop=294:18:174:12", "-pix_fmt", "rgb24", "-f", "rawvideo", "-"],
                        timeout=30)
                    check_wagon_strip(strip, fixture == "wagon_full")
                if fixture == "wagon_full":
                    if not full == protected == empty == track == replaced:
                        raise ValueError("short pack accepted cargo or a loaded wagon was collected")
                elif full != protected or empty != replaced or len({full, empty, track}) != 3:
                    raise ValueError("cargo protection, empty wagon or track image differs")
            saved = [str(second)]
            if fixture == "dive":
                saved.append("--dive")
            subprocess.run(probe + saved, cwd=ROOT, check=True)
            if not args.natural_pack:
                first.unlink()
                second.unlink()
        if args.natural_pack:
            if any((directory / f"{k}.FCS").read_bytes() != data for k, data in inputs.items()):
                raise ValueError("natural trap source generation changed")
            archive = ROOT / "build" / f"natural-{preview or renderer}-{dest.name}.zip"
            export_tower(archive, save_folder, inputs, digest, natural=True)
            print(archive, flush=True)
        if "placement" in groups:
            path = root / save_folder
            path.mkdir(exist_ok=True)
            probe = ["cargo", "run", "--quiet", "--release", "--locked", "--manifest-path",
                     str(ROOT / "engine/Cargo.toml"), "--example", "placement", "--", str(path / "C.FCS")]
            subprocess.run(probe, cwd=ROOT, check=True)
            # Side aim at one rail. Try an empty slot, failed planting and a
            # supply, then install a cart and attempt to place a second one.
            shots = [(8.8, "no-stock"), (9.4, "block-side"), (10.2, "missing-field"),
                     (11.1, "boost-supply"), (11.8, "tool"), (12.6, "cart-above"),
                     (13.2, "cart-installed"), (13.9, "track-busy")]
            run("placement", [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN), (4, DOWN),
                              (4.3, 32), (4.6, CROSS), (4.9, CROSS), (8.4, START), (8.6, R),
                              (9.1, 32), (9.7, 32), (10, R), (10.6, 32), (10.9, R),
                              (11.5, 32), (12.2, 32), (12.9, R), (13.4, 32), (13.7, R),
                              (14.2, START), (14.5, DOWN), (14.8, DOWN), (15.1, DOWN),
                              (15.4, CROSS), (16, START), (16.3, START), (16.6, UP), (16.9, CROSS)],
                shots, 19)
            if len({(dest / f"{tag}.png").read_bytes() for _, tag in shots}) != len(shots):
                raise ValueError("missing placement preview transition")
            verify_placement(dest, [tag for _, tag in shots])
            subprocess.run(probe + [str(path / "D.FCS")], cwd=ROOT, check=True)
            for name in ("C.FCS", "D.FCS"):
                (path / name).unlink()
        for group in ("guard", "guard_reload"):
            if group not in groups:
                continue
            load = [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN), (4, DOWN),
                    (4.3, CROSS), (4.6, CROSS), (9.1, START)]

            def save_and_exit(t):
                return [(t, START), (t+.3, DOWN), (t+.6, DOWN), (t+.9, DOWN), (t+1.2, CROSS),
                        (t+2.1, START), (t+2.4, START), (t+2.7, UP), (t+3, CROSS)]

            program = ["cargo", "run", "--quiet", "--locked", "--manifest-path",
                       str(ROOT / "engine/Cargo.toml"), "--example", "guard", "--"]
            for stock in ("spare", "empty"):
                name = group + "-" + stock
                root = Path(tmp) / name / "PSP"
                base = root / save_folder
                base.mkdir(parents=True)
                a, b = base / "A.FCS", base / "B.FCS"
                subprocess.run([*program, "--write", stock, a], check=True)
                initial = a.read_bytes()
                first = load + [(9.5, R), (10, L, 0.83)]
                shots = [(9.85, name + "-worn"), (12.45, name + "-broken")]
                if group == "guard_reload":
                    run(name, first + save_and_exit(12.6), shots, 18)
                    if a.read_bytes() != initial:
                        raise ValueError("lost original guard save")
                    subprocess.run([*program, "--checkpoint", stock, b], check=True)
                    middle = b.read_bytes()
                    run(name + "-again", load + [(9.7, R), (10.3, L, .83)] + save_and_exit(12.9),
                        [(9.55, name + "-restored"), (10.15, name + "-next"),
                         (12.75, name + "-landed"), (14.8, name + "-saved")], 18)
                    if b.read_bytes() != middle:
                        raise ValueError("lost broken guard save")
                    subprocess.run([*program, "--resume", stock, a], check=True)
                else:
                    run(name, first + [(12.6, R), (13.2, L, .83)] + save_and_exit(15.8),
                        shots + [(13.05, name + "-next"), (15.65, name + "-landed"),
                                 (17.7, name + "-saved")], 21)
                    if a.read_bytes() != initial:
                        raise ValueError("guard check overwrote the starting platform")
                    subprocess.run([*program, "--check", stock, b], check=True)
                verify_guard(dest, stock, group)
                if group == "guard_reload":
                    def same_image(before, after):
                        if (dest / f"{before}.png").read_bytes() != (dest / f"{after}.png").read_bytes():
                            raise ValueError(f"guard state differs between {before} and {after}")
                    same_image(name + "-broken", name + "-restored")
                    if "guard" in groups:
                        for stage in ("worn", "broken", "next", "landed"):
                            same_image(f"guard-{stock}-{stage}", name + "-" + stage)
            root = Path(tmp) / "PSP"
        if "kit" in groups:
            path = root / save_folder
            path.mkdir(exist_ok=True)
            probe = ["cargo", "run", "--quiet", "--release", "--locked", "--manifest-path",
                     str(ROOT / "engine/Cargo.toml"), "--example", "kit", "--", str(path / "C.FCS")]
            subprocess.run(probe, cwd=ROOT, check=True)
            run("kit", [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN), (4, DOWN),
                        (4.3, 32), (4.6, CROSS), (4.9, CROSS), (8.4, START),
                        (8.8, 1), (9.3, START), (9.8, CROSS), (10.1, R),
                        (10.5, 32), (10.8, 1), (11.2, START), (11.6, CROSS),
                        (11.9, R), (12.3, 32), (12.6, R, 0.65),
                        (13.8, START), (14.1, DOWN), (14.4, DOWN), (14.7, DOWN),
                        (15, CROSS), (15.6, START), (15.9, START), (16.2, UP), (16.5, CROSS)],
                [(9.1, "recipe-ready"), (9.6, "recipe-spent"), (11, "guard-ready"),
                 (12.2, "equipped"), (13.5, "ate-once"), (15.4, "kit-save")], 18)
            subprocess.run(probe + [str(path / "D.FCS")], cwd=ROOT, check=True)
            for name in ("C.FCS", "D.FCS"):
                (path / name).unlink()
        if "physics" in groups:
            path = root / save_folder
            path.mkdir(exist_ok=True)
            probe = ["cargo", "run", "--quiet", "--release", "--locked", "--manifest-path",
                     str(ROOT / "engine/Cargo.toml"), "--example", "workshop", "--", str(path / "E.FCS")]
            subprocess.run(probe, cwd=ROOT, check=True)
            run("physics", [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN), (4, DOWN),
                            (4.3, 128), (4.6, CROSS), (4.9, CROSS), (8.4, START),
                            (10.8, START), (11.1, DOWN), (11.4, DOWN), (11.7, DOWN),
                            (12, CROSS), (12.6, START), (12.9, START), (13.2, UP), (13.5, CROSS)],
                [(8.2, "physics-load"), (9, "falling"), (10.6, "landed"), (12.4, "physics-save")], 15)
            subprocess.run(probe + [str(path / "F.FCS")], cwd=ROOT, check=True)
        if "worlds" in groups:
            worlds = [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN), (4, DOWN), (4.3, 32)]
            run("create", worlds + [(4.6, 4096), (4.9, 32768), (5.2, 32768), (8.7, CROSS),
                                    (9.2, START), (9.8, START), (10.1, UP), (10.4, CROSS)],
                [(5.1, "worlds"), (9, "island-saved"), (9.6, "island")], 12)
            base = root / save_folder
            island = (base / "C.FCS").read_bytes()
            if struct.unpack_from("<III", island, 4) != (2, 1, 73) or (base / "A.FCS").exists():
                raise ValueError("new island in wrong slot")
            run("island-load", worlds + [(4.6, 32768), (4.9, 32768), (5.4, CROSS), (5.7, CROSS),
                                         (9.2, START), (9.8, START), (10.1, UP), (10.4, CROSS)],
                [(5.2, "protected"), (9.6, "island-back")], 12)
            if ((base / "C.FCS").read_bytes() != island or (base / "D.FCS").exists()
                    or (dest / "island.png").read_bytes() != (dest / "island-back.png").read_bytes()):
                raise ValueError("island restore failed")
            print("second world restored, first remains empty", flush=True)
        if "controls" in groups:
            run("save", [(2.8, DOWN), (3.1, CROSS, 0.33), (3.6, R), (4, START), (4.3, DOWN),
                         (4.6, DOWN), (4.9, DOWN), (5.2, CROSS), (5.7, START), (6, START),
                         (6.3, UP), (6.6, CROSS)],
                [(1.1, "title"), (2.6, "explore"), (3.9, "built"), (5.5, "saved"), (6.5, "exit")], 8)
            slot = root / save_folder / "A.FCS"
            data = slot.read_bytes()
            if (len(data) < 88 or struct.unpack_from("<III", data, 4) != (2, 1, 7)
                    or data[77] != 10 or struct.unpack_from("<I", data, 64)[0] != 1 or zlib.crc32(data[:-4]) != int.from_bytes(data[-4:], "little")):
                raise ValueError("expected one ember block")
            run("load", [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN), (4, DOWN),
                         (4.3, CROSS), (4.6, CROSS), (7.2, START), (7.8, START), (8.1, UP), (8.4, CROSS)],
                [(4.5, "confirm"), (7, "loaded"), (7.6, "restored")], 10)
            if slot.read_bytes() != data or (dest / "built.png").read_bytes() != (dest / "restored.png").read_bytes():
                raise ValueError("reloaded scene or slot differs")
            print("reload matches", flush=True)
            run("test", [(2.8, START), (3.1, UP), (3.4, UP), (3.8, CROSS),
                         (12, START), (12.4, 1), (12.7, UP), (13, R, 0.6),
                         (13.9, START), (14.2, UP), (14.5, CROSS)],
                [(3, "guide"), (3.7, "trial"), (8, "auto"), (11.7, "report"),
                 (12.6, "debug"), (13.8, "glide")], 16)
            reports = [l for l in (dest / "test.log").read_text().splitlines() if l.startswith("FC TRIAL ")]
            if len(reports) != 1 or slot.read_bytes() != data:
                raise ValueError("trial did not finish or changed a save")
            n, us, avg, low, tail, gaps, fallback, peak = map(int, reports[0].split()[2:])
            if us < 5000000 or avg != 10000000*n//us or gaps or min(low, tail, peak) <= 0:
                raise ValueError("inconsistent trial")
            print(reports[0])
            run("bag", [(2.8, DOWN), (3.1, 1), (3.4, 32), (3.7, 4096), (4, CROSS),
                        (4.4, START), (4.7, DOWN), (5, DOWN), (5.3, DOWN), (5.6, CROSS), (6, CROSS),
                        (6.5, START), (6.8, START), (7.1, UP), (7.4, CROSS)],
                [(3.9, "pack"), (4.3, "bar"), (5.9, "bag-confirm")], 9)
            new = (slot.parent / "B.FCS").read_bytes()
            if (struct.unpack_from("<III", new, 4) != (2, 2, 7)
                    or zlib.crc32(new[:-4]) != int.from_bytes(new[-4:], "little")
                    or slot.read_bytes() != data):
                raise ValueError("new inventory or previous generation damaged")
            run("reload-bag", [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN), (4, DOWN),
                         (4.3, CROSS), (4.6, CROSS), (7.2, START), (7.8, START), (8.1, UP), (8.4, CROSS)],
                [(7.6, "restored-bar")], 10)
            if (dest / "bar.png").read_bytes() != (dest / "restored-bar.png").read_bytes():
                raise ValueError("inventory HUD changed on load")
            print("custom hotbar and rotation restored")
        if "night" in groups:
            run("night", [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, R),
                         (4.0, START), (4.3, DOWN), (4.6, 1), (4.9, 64), (5.2, 32),
                         (5.5, 32), (5.8, CROSS), (6.1, CROSS, 0.33), (6.6, R),
                         (7.8, START), (8.1, UP), (8.4, CROSS)],
                [(2.6, "day"), (4.2, "night"), (5.7, "pearl"), (6.5, "shade"), (7.7, "lamp")], 10)
            if (dest / "day.png").read_bytes() == (dest / "night.png").read_bytes():
                raise ValueError("day and night should differ")

        if groups & {"shafts", "replacement"}:
            # Generate a new save by walking and mining on the host. From
            # the first use of the pick, all inputs here are digital.
            program = ["cargo", "run", "--quiet", "--locked", "--manifest-path",
                       str(ROOT / "engine/Cargo.toml"), "--example", "first_materials", "--"]
            routes = []
            if "shafts" in groups:
                routes.extend(("shaft-" + s, s, "--shaft", "--check")
                              for s in dict.fromkeys(args.shaft_seed or islands))
            if "replacement" in groups:
                routes.append(("worn", "8111", "--worn", "--check-worn"))
            for name, seed, write_mode, check_mode in routes:
                root = Path(tmp) / name / "PSP"
                base = root / save_folder
                base.mkdir(parents=True)
                a, b = base / "A.FCS", base / "B.FCS"
                script = subprocess.check_output([*program, write_mode, seed, a], text=True)
                original = a.read_bytes()
                load = [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN), (4, DOWN),
                        (4.3, CROSS), (4.6, CROSS), (9.7, START)]
                run(name, *ascent_route(script, load, [], name))
                if a.read_bytes() != original:
                    raise ValueError("ascent overwrote the mining checkpoint")
                subprocess.run([*program, check_mode, seed, b], check=True)
                if ffmpeg := shutil.which("ffmpeg"):
                    stages = ["bottom"]
                    if name == "worn":
                        stages += ["last", "spent", "ready", "equipped", "used"]
                    for stage in stages:
                        frame = subprocess.check_output([
                            ffmpeg, "-v", "error", "-i", dest / f"{name}-{stage}.png",
                            "-vf", "crop=480:272:0:0", "-pix_fmt", "rgb24", "-f", "rawvideo", "-"])
                        check_gear_stock(frame, empty=stage == "spent")
                else:
                    print("FFmpeg missing, skipping equipment pixel check", flush=True)
            root = Path(tmp) / "PSP"
        for route, prefix, mode in (("first_tools", "first", ""),
                                    ("first_bucket", "forged", "--bucket"),
                                    ("first_gear", "armored", "--gear")):
            if route not in groups:
                continue
            root = Path(tmp) / route / "PSP"
            root.mkdir(parents=True)
            program = ["cargo", "run", "--quiet", "--locked", "--manifest-path",
                       str(ROOT / "engine/Cargo.toml"), "--example", "first_tools", "--"]
            script = subprocess.check_output([*program, mode+"-route" if mode else "--route"], text=True)
            buttons, shots, end = survival_route(script, prefix)
            run(route, buttons, sorted(shots), end, timeout=420)
            save = root / save_folder / "A.FCS"
            subprocess.run([*program, *([mode] if mode else []), save], check=True)
            original = save.read_bytes()
            run(prefix+"-restore", [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN), (4, DOWN),
                 (4.3, CROSS), (4.6, CROSS), (9.7, START), (10.4, START), (10.7, UP), (11, CROSS)],
                [(9.95 if route == "first_gear" else 10.1, prefix+"-restored")], 13)
            if save.read_bytes() != original or save.with_name("B.FCS").exists():
                raise ValueError("restoring changed the survival save")
            view = "resumed" if route == "first_gear" else "surface"
            if (dest / f"{prefix}-{view}.png").read_bytes() != (dest / f"{prefix}-restored.png").read_bytes():
                raise ValueError("restoring changed the survival view")
            if route == "first_gear" and not isolated:
                verify_camp(dest)
            if mode and not isolated:
                # Only this test's new world, never a player's memory stick.
                with (dest / f"{prefix}.fcs").open("xb") as out:
                    out.write(original)
        if "survival" in groups:
            root = Path(tmp) / "survival/PSP"
            root.mkdir(parents=True)
            run("survival", [(2.8, START), (3.1, DOWN), (3.4, 4096), (3.7, START), (4, DOWN),
                 (4.3, 32), (4.6, CROSS, 0.33), (5.2, 256, 0.30), (5.8, 1),
                 (6.1, R), (6.4, R), (6.7, R), (7, 32), (7.3, START),
                 (7.7, CROSS), (8, START), (8.3, DOWN), (8.6, DOWN), (8.9, DOWN),
                 (9.2, CROSS), (9.6, START), (9.9, START), (10.2, UP), (10.5, CROSS)],
                [(3.6, "style"), (5.35, "mining"), (6, "loot"), (7.55, "craft"), (9.5, "kept")], 12)
            data = (root / save_folder / "A.FCS").read_bytes()
            n, = struct.unpack_from("<I", data, 64)
            at = 68 + 10*n
            if (not n or data[at] != 1 or data[at+5+1] != 47 or
                    struct.unpack_from("<H", data, at+5+9+2*47)[0] < 1):
                raise ValueError("expected collected turf crafted into seed")


if __name__ == "__main__":
    main()
