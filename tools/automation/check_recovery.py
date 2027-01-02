"""Replay recovery in ordinary survival using generated, isolated saves."""
import argparse
import hashlib
import os
from pathlib import Path
import secrets
import subprocess
from tempfile import TemporaryDirectory

from check_demo import START, UP, DOWN, L, R, SELECT, CROSS
from check_harvest import run_game
from run_benchmark import ROOT, LOCAL, verify

STORES = ("full", "water", "split")
CASES = (*STORES, "above", "below", "legacy", "empty", "edge")


def route(case, store):
    keys = [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN), (4, DOWN),
            (4.3, CROSS), (4.6, CROSS), (8.4, START)]
    stop = 11
    if store:
        # Freeze the world clock for the transfer. Hold CROSS to check
        # that the next batch isn't moved while the button is still down.
        keys.append((9.4, SELECT))
        if case == "split":
            keys.append((9.65, UP))
        keys.extend([(9.9, 4096 if case == "water" else R),
                     (10.4, CROSS, .28), (10.9, 8192)])
        stop = 11.9
    elif case == "split":
        keys.append((9.4, UP))
    elif case == "above":
        keys.append((9.4, R))
    elif case == "below":
        keys.append((9.4, L, .25))
    keys.extend([(stop, START), (stop+.3, DOWN), (stop+.6, DOWN), (stop+.9, DOWN),
                 (stop+1.2, CROSS), (stop+2, START), (stop+2.3, START),
                 (stop+2.6, UP), (stop+2.9, CROSS)])
    tag = case+"-store" if store else case
    shots = [(round(8.52+i/10, 2), f"{tag}-{i:03}") for i in range(33 if store else 24)]
    shots.append((stop+1.8, tag+"-saved"))
    return keys, shots, 17


def check_line(raw, width, text, stripe):
    """Eight-pixel character cells and a four-pixel colored edge."""
    if len(raw) != width*18*3:
        raise ValueError("truncated recovery label")
    cells = [bytearray(64) for _ in text]
    dark = bytes.fromhex("182332")
    for i in range(0, len(raw), 3):
        x, y = i//3 % width, i//3//width
        rgb = raw[i:i+3]
        if rgb == b"\xff"*3 and 10 <= x < 10+len(text)*8 and 5 <= y < 13:
            cells[(x-10)//8][(y-5)*8+(x-10)%8] = 1
        elif rgb != (stripe if x < 4 else dark):
            raise ValueError("recovery hint outside its backing")
    glyphs = {}
    for ch, cell in zip(text, cells):
        if (ch == " ") != (not any(cell)) or glyphs.setdefault(ch, cell) != cell:
            raise ValueError(f"wrong recovery text for {text}")
    if len({bytes(c) for c in cells}) != len(glyphs):
        raise ValueError("different recovery letters share an image")


def check_images(dest, case):
    def crop(frame, y, width):
        return subprocess.check_output(["ffmpeg", "-v", "error", "-threads", "1",
                                        "-i", dest / (frame+".png"), "-vf", f"crop={width}:18:12:{y}",
                                        "-pix_fmt", "rgb24", "-f", "rawvideo", "-"], timeout=30)

    gold, red = bytes.fromhex("ffdc80"), bytes.fromhex("f47975")

    def clear(frame):
        if crop(frame, 143, 196).startswith(red*4) or crop(frame, 163, 208).startswith(gold*4):
            raise ValueError("unexpected recovery marker")

    if case in STORES:
        for suffix in ("-006", "-022", "-store-006"):
            hint = {"water": "STORE WATER PAIL X999", "full": "STORE BASALT X10",
                    "split": "STORE BASALT X12" if suffix == "-006" else "STORE BASALT X11"}[case]
            frame = case+suffix
            check_line(crop(frame, 163, 208), 208, "RECOVER HERE  8 81 8", gold)
            check_line(crop(frame, 143, 196), 196, hint, red)
        if case == "split" and crop("split-006", 143, 196) == crop("split-022", 143, 196):
            raise ValueError("the remaining count was not updated")
        clear(case+"-store-031")
    elif case in ("above", "below"):
        where = "ABOVE  8 83 8" if case == "above" else "BELOW  8 79 8"
        check_line(crop(case+"-006", 163, 208), 208, "RECOVER "+where, gold)
        clear(case+"-021")
    elif case == "edge":
        check_line(crop("edge-006", 163, 336), 336, "RECOVER LEFT  -100000000 95 -100000000", gold)
    else:
        clear(case+"-006")
        clear(case+"-022")


def check(case, dest, package):
    probe = ["cargo", "run", "--quiet", "--locked", "--manifest-path",
             ROOT / "engine/Cargo.toml", "--example", "recovery", "--", case]
    with TemporaryDirectory(dir=LOCAL) as tmp:
        mem = Path(tmp)
        pbp = mem / "EBOOT.PBP"
        pbp.write_bytes(package)
        saves = mem / "PSP/FARCRAFT_DEV"
        saves.mkdir(parents=True)
        a, b = saves / "A.FCS", saves / "B.FCS"
        subprocess.run([*probe, a], check=True)
        (dest / (case+"-start.fcs")).write_bytes(a.read_bytes())
        for store in ([False, True] if case in STORES else [False]):
            previous, current = (b, a) if store else (a, b)
            original = previous.read_bytes()
            label = case+"-store" if store else case
            run_game(mem, dest, pbp, label, route(case, store))
            if set(saves.glob("*.FCS")) != {a, b} or previous.read_bytes() != original:
                raise ValueError("lost the previous generation")
            (dest / (label+".fcs")).write_bytes(current.read_bytes())
            subprocess.run([*probe, previous, current], check=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--case", action="append", choices=CASES)
    args = parser.parse_args()
    os.umask(0o077)
    folder = ROOT / "build/demo-ppsspp"
    verify(folder, "farcraft-psp.prx")
    package = (folder / "EBOOT.PBP").read_bytes()
    if package != (ROOT / "build/demo/EBOOT.PBP").read_bytes():
        raise ValueError("ordinary PBP differs from verified build")
    dest = ROOT / "results/screenshots" / f"recovery-{secrets.token_hex(4)}"
    dest.mkdir()
    print(dest, hashlib.sha256(package).hexdigest(), flush=True)
    cases = dict.fromkeys(args.case or CASES)
    for case in cases:
        check(case, dest, package)
        check_images(dest, case)
    if {"legacy", "empty"} <= cases.keys():
        for i in range(24):
            if (dest / f"legacy-{i:03}.png").read_bytes() != (dest / f"empty-{i:03}.png").read_bytes():
                raise ValueError("empty legacy site changed the view")


if __name__ == "__main__":
    main()
