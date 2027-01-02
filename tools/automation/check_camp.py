"""Dive after the first meal, reload at the camp and collect all lost items."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import secrets
import subprocess
from tempfile import TemporaryDirectory

from check_shore import record_leg
from run_benchmark import LOCAL, ROOT, verify


def check_trip(trace, motion, returning, *, submerged=False):
    lines = trace.splitlines()
    if lines.count("FC CAMP") != 1 or lines.count("FC EXIT") != 1 or "FC SHORE" in lines:
        raise ValueError("wrong input trace or missing exit")
    regions = []
    # A single outer strip can take more than one swap per replacement.
    limit = 0
    for row in motion:
        pos = row["chunk_x"], row["chunk_z"]
        if not regions or regions[-1] != pos:
            if regions:
                limit = 13
            regions.append(pos)
        if row["rejected"] or row["center_miss"]:
            raise ValueError("missing center or rejected mesh")
        if row["fallback"] > limit:
            raise ValueError("unexpected growth of the outer strip")
        limit = row["fallback"]
    expected = [(0, 0), (1, 0)] if returning else [(1, 0), (0, 0)]
    if submerged:
        expected = [(1, 0)]
    if regions != expected:
        raise ValueError(f"wrong camp transitions {regions}")
    if motion[-1]["fallback"] or motion[-1]["pending"]:
        raise ValueError("terrain did not settle before saving")


def hud_frames(dest, name, count):
    # The bottom four rows of this crop hold the three status bars.
    raw = subprocess.check_output(["ffmpeg", "-v", "error", "-xerror", "-threads", "1",
                                   "-i", dest / f"{name}-%03d.png", "-vf", "crop=208:42:12:163",
                                   "-pix_fmt", "rgb24", "-f", "rawvideo", "-"], timeout=60)
    size = 208 * 42 * 3
    if len(raw) != size * count:
        raise ValueError("incomplete HUD sequence")
    return [raw[i:i+size] for i in range(0, len(raw), size)]


def check_banner(strip, word):
    """Match the spacing and margins of the island's grave coordinates."""
    if len(strip) != 208*18*3:
        raise ValueError("incomplete recovery strip")
    marks = set()
    for i in range(0, len(strip), 3):
        x, y = i//3 % 208, i//3//208
        pixel = strip[i:i+3]
        if pixel == b"\xff"*3 and 10 <= x < 202 and 5 <= y < 13:
            marks.add((x-10)//8)
        elif pixel != bytes.fromhex("ffdc80" if x < 4 else "182332"):
            raise ValueError("recovery text exceeds its backing")
    if marks != {i for i, c in enumerate(f"RECOVER {word}  31 21 6") if c != " "}:
        raise ValueError(f"wrong spacing or missing {word} hint")


def banner(frame):
    return frame[:208*18*3]


def check_turn(frames):
    labels = [banner(frames[i]) for i in (2, 18, 31, 45, 60)]
    for strip, word in zip(labels, ("RIGHT", "AHEAD", "LEFT", "BEHIND", "RIGHT")):
        check_banner(strip, word)
    if len(set(labels)) != 4 or labels[0] != labels[-1]:
        raise ValueError("recovery direction did not follow a full turn")


def status_bar(frame, start, width, color):
    rgb = bytes.fromhex(color)
    offsets = ((208*y+start)*3 for y in range(38, 42))
    rows = [frame[i:i+width*3] for i in offsets]
    fill = rows[0].count(rgb)
    if any(row != rgb*fill + bytes.fromhex("182332")*(width-fill) for row in rows):
        raise ValueError("incomplete status bar")
    return fill


def check_vitals(home, back):
    # The first image is the load menu. Compare every subsequent sample.
    def health(seq):
        return [status_bar(r, 8, 80, "f47975") for r in seq[1:]]

    def air(seq):
        return [status_bar(r, 161, 40, "80e3fc") for r in seq[1:]]

    hp = health(home)
    oxygen = air(home)
    changes = [v for i, v in enumerate(hp) if i == 0 or hp[i-1] != v]
    if changes != list(range(80, 0, -8)) + [80] or oxygen[0] != 40 or oxygen[-1] != 40:
        raise ValueError("expected one drowning and a full recovery")
    if any(o for h, o in zip(hp, oxygen) if h < 80):
        raise ValueError("health fell before air ran out")
    swim = air(back)
    if min(health(back)) != 80 or not 0 < min(swim) < 40 or swim[-1] != 40:
        raise ValueError("unsafe return or missing surfacing")


def check_images(dest):
    home = hud_frames(dest, "home", 220)
    back = hud_frames(dest, "return", 100)
    check_vitals(home, back)
    right = banner(home[215])
    check_banner(right, "RIGHT")
    if right != banner(back[2]):
        raise ValueError("cold restart changed recovery instructions")
    ahead = banner(back[30])
    check_banner(ahead, "AHEAD")
    stripe = bytes.fromhex("ffdc80")*4
    for frames, initial, first, last in ((home, False, 161, 163), (back, True, 76, 79)):
        flags = [r.startswith(stripe) for r in frames[1:]]
        changes = [i for i, (a, b) in enumerate(zip([initial]+flags, flags), 1) if a != b]
        if len(changes) != 1 or not first <= changes[0] <= last:
            raise ValueError("recovery marker flickered or persisted after collection")
        # One cell to the side is within the pickup box. The last few steps
        # should not instruct a turn just before automatic collection.
        if frames is back and any(banner(frame) != ahead for frame in back[30:changes[0]]):
            raise ValueError("unnecessary turn on a straight approach")


def run(source, dest, air=False):
    folder = ROOT / "build/timing-ppsspp-stable-camp"
    verify(folder, "farcraft-psp.prx")
    package = (folder / "EBOOT.PBP").read_bytes()
    digest = hashlib.sha256(package).hexdigest()
    print(dest, digest, flush=True)
    meal = source.read_bytes()
    with TemporaryDirectory(dir=LOCAL) as tmp:
        mem = Path(tmp)
        (mem / "EBOOT.PBP").write_bytes(package)
        saves = mem / "PSP/FARCRAFT_PREVIEW"
        saves.mkdir(parents=True)
        a, b = saves / "A.FCS", saves / "B.FCS"
        b.write_bytes(meal)
        legs = [("air", b, a, 11.8)] if air else [("home", b, a, 22), ("return", a, b, 10)]
        for name, previous, current, seconds in legs:
            original = previous.read_bytes()
            trace, motion, totals = record_leg(mem, dest, name, digest, seconds, frequency=10)
            if previous.read_bytes() != original or set(saves.glob("*.FCS")) != {a, b}:
                raise ValueError("lost the previous save")
            data = current.read_bytes()
            (dest / (name + ".fcs")).write_bytes(data)
            check_trip(trace, motion, name == "return", submerged=air)
            totals["sha256"] = digest
            (dest / (name + "-active.json")).write_text(json.dumps(totals, indent=2)+"\n")
            print(name, len(data), "bytes", len(motion), "swaps", totals["center_miss"], "center misses", flush=True)
    if source.read_bytes() != meal:
        raise ValueError("meal save has changed")
    if air:
        resume_air(dest)
        compare_air(source, dest)
        return
    check_images(dest)
    subprocess.run(["cargo", "run", "--quiet", "--locked", "--manifest-path", ROOT / "engine/Cargo.toml",
                    "--example", "first_tools", "--", "--camp", source, dest / "home.fcs", dest / "return.fcs"],
                   check=True)


def check_air_reload(wait, rise):
    if len(wait) != 58 or len(rise) != 58:
        raise ValueError("incomplete underwater replay")
    stripe = bytes.fromhex("ffdc80")*4
    for frames in (wait, rise):
        hp = [status_bar(r, 8, 80, "f47975") for r in frames]
        air = [status_bar(r, 161, 40, "80e3fc") for r in frames]
        marks = [banner(r).startswith(stripe) for r in frames]
        if hp[0] != 72 or air[0] != 0:
            raise ValueError("missing initial damage")
        if frames is rise:
            if any(marks) or min(hp) != 72 or hp != sorted(hp) or hp[-1] != 76:
                raise ValueError("lost health or items on ascent")
            if air != sorted(air) or air[6] == 0 or air[22] != 40:
                raise ValueError("failed to breathe after swimming up")
        else:
            changes = [i for i in range(1, len(hp)) if hp[i] != hp[i-1]]
            if [hp[i] for i in changes] != list(range(64, 0, -8)) + [80]:
                raise ValueError("wrong drowning damage after restart")
            if not (2 <= changes[0] <= 4 and 43 <= changes[-1] <= 45):
                raise ValueError("lost drowning interval across a save")
            for i, frame in enumerate(frames):
                after = i >= changes[-1]
                if marks[i] != after or air[i] != (40 if after else 0):
                    raise ValueError("incorrect oxygen or recovery marker")
                if after:
                    check_banner(banner(frame), "RIGHT")


def compare_air(source, dest):
    check_air_reload(hud_frames(dest, "wait", 58), hud_frames(dest, "rise", 58))
    subprocess.run(["cargo", "run", "--quiet", "--locked", "--manifest-path", ROOT / "engine/Cargo.toml",
                    "--example", "first_tools", "--", "--air", source, dest / "air.fcs",
                    dest / "wait.fcs", dest / "rise.fcs"], check=True)


def ordinary_pbp(dest):
    folder = ROOT / "build/demo-ppsspp"
    verify(folder, "farcraft-psp.prx")
    package = (folder / "EBOOT.PBP").read_bytes()
    if package != (ROOT / "build/demo/EBOOT.PBP").read_bytes():
        raise ValueError("ordinary PBP differs from verified build")
    print(dest, hashlib.sha256(package).hexdigest(), flush=True)
    return package


def resume_air(dest):
    """Replay from just after the first loss of health, with ordinary inputs."""
    from check_harvest import run_game
    from check_demo import START, DOWN, UP, CROSS, R
    package = ordinary_pbp(dest)
    start = (dest / "air.fcs").read_bytes()
    for label in ("wait", "rise"):
        with TemporaryDirectory(dir=LOCAL) as tmp:
            mem = Path(tmp)
            pbp = mem / "EBOOT.PBP"
            pbp.write_bytes(package)
            saves = mem / "PSP/FARCRAFT_DEV"
            saves.mkdir(parents=True)
            a, b = saves / "A.FCS", saves / "B.FCS"
            a.write_bytes(start)
            keys = [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN), (4, DOWN),
                    (4.3, CROSS), (4.6, CROSS), (8.4, START)]
            if label == "rise":
                keys.append((8.6, R, 5.7))
            keys.extend([(14.4, START), (14.7, DOWN), (15., DOWN), (15.3, DOWN),
                         (15.6, CROSS), (16.4, START), (16.7, START), (17., UP), (17.3, CROSS)])
            shots = [(round(8.52+i/10, 2), f"{label}-{i:03}") for i in range(58)]
            shots.append((16.2, label+"-saved"))
            run_game(mem, dest, pbp, label, (keys, shots, 20))
            if set(saves.glob("*.FCS")) != {a, b} or a.read_bytes() != start:
                raise ValueError("submerged save overwritten")
            (dest / (label+".fcs")).write_bytes(b.read_bytes())
            print(label, b.stat().st_size, "bytes", flush=True)


def turn(source, dest):
    """Load the previous generation in an ordinary PBP and turn with Circle."""
    from check_harvest import run_game
    from check_demo import START, DOWN, UP, CROSS
    package = ordinary_pbp(dest)
    data = source.read_bytes()
    with TemporaryDirectory(dir=LOCAL) as tmp:
        mem = Path(tmp)
        pbp = mem / "EBOOT.PBP"
        pbp.write_bytes(package)
        saves = mem / "PSP/FARCRAFT_DEV"
        saves.mkdir(parents=True)
        previous = saves / "A.FCS"
        previous.write_bytes(data)
        buttons = [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN), (4, DOWN),
                   (4.3, CROSS), (4.6, CROSS), (9.7, START), (10.1, 8192, 2.68),
                   (13.3, START), (13.6, UP), (13.9, CROSS)]
        shots = [(round(9.9+i/20, 2), f"turn-{i:03}") for i in range(65)]
        run_game(mem, dest, pbp, "turn", (buttons, shots, 16))
        if set(saves.glob("*.FCS")) != {previous} or previous.read_bytes() != data or source.read_bytes() != data:
            raise ValueError("turning changed the save")
    check_turn(hud_frames(dest, "turn", 65))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path, help="meal.fcs from check_harvest.py or home.fcs for --turn")
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--air", action="store_true", help="save when out of air, then wait or swim up")
    group.add_argument("--turn", action="store_true", help="check recovery directions in the ordinary PBP")
    args = parser.parse_args()
    os.umask(0o077)
    dest = ROOT / "results/screenshots" / f"camp-{secrets.token_hex(4)}"
    dest.mkdir()
    if args.turn:
        turn(args.source.resolve(), dest)
    else:
        run(args.source.resolve(), dest, args.air)


if __name__ == "__main__":
    main()
