"""Plant, harvest, replant and eat in the ordinary PBP after the walk to the ocean."""
import argparse
import hashlib
import os
from pathlib import Path
import secrets
import subprocess
from tempfile import TemporaryDirectory

from check_demo import ascent_route, START, CROSS, UP, DOWN
from run_benchmark import ROOT, LOCAL, verify


def check_crop_strip(rgb, *, green, wet_field=False):
    """Check both the highlight and text stay inside the 294 by 18 px backing."""
    if len(rgb) != 294*18*3:
        raise ValueError("incomplete crop label")
    accent = bytes.fromhex("60b3e3" if wet_field else "65eba2" if green else "ffdc80")
    dark = bytes.fromhex("182332")
    ink = 0
    for y in range(18):
        row = rgb[294*y*3:294*(y+1)*3]
        if not row.startswith(accent*4 + dark*5) or not row.endswith(dark*3):
            raise ValueError("wrong crop indicator or label overrun")
        for x in range(9, 291):
            pixel = row[3*x:3*x+3]
            if pixel == b"\xff"*3:
                ink += 1
            elif pixel != dark:
                raise ValueError("uncovered text background")
    if ink < 120:
        raise ValueError("crop instructions missing")


def check_growth(first, second, ripe):
    for rgb in (first, second, ripe):
        check_crop_strip(rgb, green=True)
    # Only the one-digit stage can change between two growing seed labels.
    changed = {i//3 % 294 for i, (a, b) in enumerate(zip(first, second)) if a != b}
    if not changed or not changed <= set(range(51, 59)) or ripe in (first, second):
        raise ValueError("unexpected seed stages")


def check_meal_food(raw, food):
    """Each point of food fills three columns on all four HUD rows."""
    if not 0 <= food <= 20:
        raise ValueError("invalid food")
    row = bytes.fromhex("f8d474")*(food*3) + bytes.fromhex("182332")*((20-food)*3)
    if raw != row*4:
        raise ValueError(f"expected food {food}/20")


def check_meal_icons(pack, selected):
    """Compare the silhouettes and placement of four crops and the empty pail."""
    if len(pack) != 5 or len(selected) != 3:
        raise ValueError("missing item tile")
    background = bytes.fromhex("162130")
    shapes = set()
    for tile, highlight in zip(pack, ("f3c37b", "c4ef7b", "ffe480", "ffefae", "223245")):
        pixels = [tile[i:i+3] for i in range(0, len(tile), 3)]
        mask = tuple(rgb != background for rgb in pixels)
        if (len(tile) != 16*16*3 or not 80 <= sum(mask) <= 180
                or pixels.count(bytes.fromhex(highlight)) < 8 or mask in shapes):
            raise ValueError("incorrect or indistinguishable farming icon")
        shapes.add(mask)
    if tuple(selected) != (pack[1], pack[3], pack[4]):
        raise ValueError("hotbar and inventory icons disagree")


def check_crop_images(dest, case, gear):
    def sample(label, area):
        return subprocess.check_output(["ffmpeg", "-v", "error", "-threads", "1",
                                        "-i", dest / f"{case}-{label}.png", "-vf", "crop="+area,
                                        "-pix_fmt", "rgb24", "-f", "rawvideo", "-"], timeout=30)

    def strip(label):
        return sample(label, "294:18:174:12")

    if case == "meal":
        pack = [sample("recipe", f"16:16:{x}:{y}")
                for x, y in ((36, 60), (179, 60), (322, 60), (36, 91), (322, 184))]
        check_meal_icons(pack, (sample("seeds", "16:16:48:237"), sample("serve", "16:16:48:237"),
                                sample("eat", "16:16:24:237")))
        # 0.9 s is the jump apex, before the separate R press plants the seed.
        check_crop_strip(strip("009"), green=False, wet_field=True)
        check_growth(strip("sprout"), strip("progress"), strip("ripe"))
        before = 9 if gear else 10
        for label, food in (("seeds", before), ("serve", before), ("eat", before+6), ("restored", before+6)):
            check_meal_food(sample(label, "60:4:108:201"), food)
    else:
        field, sown = strip("plant"), strip("sown")
        check_crop_strip(field, green=False)
        check_crop_strip(sown, green=False)
        if field == sown:
            raise ValueError("planted field still shows the same help")
        if case == "wet":
            check_growth(strip("growing"), strip("140"), strip("ripe"))
        elif strip("finish") != sown:
            raise ValueError("unexpected dry seed growth")
    if (dest / f"{case}-finish.png").read_bytes() != (dest / f"{case}-restored.png").read_bytes():
        raise ValueError("the harvest view changed on reload")


def route(script, case, gear=False):
    buttons = [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN), (4, DOWN),
               (4.3, CROSS), (4.6, CROSS), (9.7, START)]
    buttons, shots, end = ascent_route(script, buttons, [], case)
    stop = buttons[-9][0]
    shots.extend((round(10.12+i/10, 5), f"{case}-{i:03}") for i in range(int((stop-10.12)*10)))
    if case == "meal" and gear:
        # After loading the equipped survivor the first input arrived a
        # tick early. Shift the entire trace, including the harvest and its
        # captures. Moving START alone leaves the field timer out of phase.
        buttons = [(round(t+1/59.94, 5) if t >= 10.1 else t, *rest) for t, *rest in buttons]
        shots = [(round(t+1/59.94, 5), label) for t, label in shots]
    return buttons, sorted(shots), end


def run_game(tmp, dest, package, label, inputs):
    buttons, shots, end = inputs
    keys = ",".join(f"{t}:{k}:{length[0] if length else 0.1}" for t, k, *length in buttons)
    screens = ",".join(f"{t}:{dest}/{name}.png" for t, name in shots)
    log = dest / f"{label}.log"
    with log.open("xb") as out:
        subprocess.run([LOCAL / "squashfs-root/bin/PPSSPPHeadless", "--graphics=software",
                        f"--memstick={tmp}", f"--timeout-emulated={end}", f"--press={keys}",
                        f"--screenshot-at={screens}", package], cwd=tmp,
                       env=dict(os.environ, HOME=str(tmp)), stdout=out, stderr=subprocess.STDOUT,
                       timeout=240, check=True)
    lines = log.read_text().splitlines()
    if "FC EXIT" not in lines or "FC SHORE" in lines or (tmp / "PSP/FARCRAFT_PREVIEW").exists():
        raise ValueError("expected a normal game and clean exit")
    if not all((dest / f"{name}.png").exists() for _, name in shots):
        raise ValueError("incomplete field capture")


def check(source, data, package, dest, case, gear):
    program = ["cargo", "run", "--quiet", "--locked", "--manifest-path", ROOT / "engine/Cargo.toml",
               "--example", "first_tools", "--", "--gear-field" if gear else "--field", case, source]
    script = subprocess.check_output(program, text=True)
    with TemporaryDirectory(dir=LOCAL) as tmp:
        root = Path(tmp)
        pbp = root / "EBOOT.PBP"
        pbp.write_bytes(package)
        saves = root / "PSP/FARCRAFT_DEV"
        saves.mkdir(parents=True)
        previous, current = saves / "B.FCS", saves / "A.FCS"
        if case == "meal":
            previous, current = current, previous
        previous.write_bytes(data)
        run_game(root, dest, pbp, case, route(script, case, gear))
        if set(saves.glob("*.FCS")) != {previous, current} or previous.read_bytes() != data:
            raise ValueError("lost the previous generation")
        result = current.read_bytes()
        (dest / f"{case}.fcs").write_bytes(result)
        subprocess.run([*program, current], check=True)
        restore = ([(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN), (4, DOWN),
                    (4.3, CROSS), (4.6, CROSS), (9.7, START), (10.4, START), (10.7, UP), (11, CROSS)],
                   [(9.85, case+"-restored")], 13)
        run_game(root, dest, pbp, case+"-load", restore)
        if current.read_bytes() != result or previous.read_bytes() != data or source.read_bytes() != data:
            raise ValueError("restoring changed a generation")
        check_crop_images(dest, case, gear)
        print(case, "saved and restored", len(result), "bytes", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path, help="sea.fcs from check_shore.py without --refill, or wet.fcs for --case meal")
    parser.add_argument("--case", choices=("wet", "dry", "meal"), action="append")
    parser.add_argument("--gear", action="store_true", help="continue the first_gear camp with an equipped pick")
    args = parser.parse_args()
    if args.case and "meal" in args.case and len(set(args.case)) != 1:
        parser.error("meal requires the first harvest save from --case wet")
    os.umask(0o077)
    source = args.source.resolve()
    data = source.read_bytes()
    folder = ROOT / "build/demo"
    built = ROOT / "build/demo-ppsspp"
    verify(built, "farcraft-psp.prx")
    package = (folder / "EBOOT.PBP").read_bytes()
    if package != (built / "EBOOT.PBP").read_bytes():
        raise ValueError("ordinary PBP differs from verified build")
    dest = ROOT / "results/screenshots" / f"harvest-{secrets.token_hex(4)}"
    dest.mkdir()
    print(dest, hashlib.sha256(package).hexdigest(), flush=True)
    for case in dict.fromkeys(args.case or ("wet", "dry")):
        check(source, data, package, dest, case, args.gear)


if __name__ == "__main__":
    main()
