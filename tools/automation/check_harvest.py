"""Grow the first grain from the sea.fcs produced by check_shore, in the normal PBP."""
import argparse
import hashlib
import os
from pathlib import Path
import secrets
import subprocess
from tempfile import TemporaryDirectory

from check_demo import ascent_route, START, CROSS, UP, DOWN
from run_benchmark import ROOT, LOCAL, verify


def route(script, case):
    buttons = [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN), (4, DOWN),
               (4.3, CROSS), (4.6, CROSS), (9.7, START)]
    buttons, shots, end = ascent_route(script, buttons, [], case)
    stop = buttons[-9][0]
    shots.extend((round(10.12+i/10, 5), f"{case}-{i:03}") for i in range(int((stop-10.12)*10)))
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


def check(source, data, package, dest, case):
    program = ["cargo", "run", "--quiet", "--locked", "--manifest-path", ROOT / "engine/Cargo.toml",
               "--example", "first_tools", "--", "--field", case, source]
    script = subprocess.check_output(program, text=True)
    with TemporaryDirectory(dir=LOCAL) as tmp:
        root = Path(tmp)
        pbp = root / "EBOOT.PBP"
        pbp.write_bytes(package)
        saves = root / "PSP/FARCRAFT_DEV"
        saves.mkdir(parents=True)
        sea, field = saves / "B.FCS", saves / "A.FCS"
        sea.write_bytes(data)
        run_game(root, dest, pbp, case, route(script, case))
        if set(saves.glob("*.FCS")) != {sea, field} or sea.read_bytes() != data:
            raise ValueError("lost the previous generation")
        result = field.read_bytes()
        (dest / f"{case}.fcs").write_bytes(result)
        subprocess.run([*program, field], check=True)
        restore = ([(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN), (4, DOWN),
                    (4.3, CROSS), (4.6, CROSS), (9.7, START), (10.4, START), (10.7, UP), (11, CROSS)],
                   [(9.85, case+"-restored")], 13)
        run_game(root, dest, pbp, case+"-load", restore)
        if field.read_bytes() != result or sea.read_bytes() != data or source.read_bytes() != data:
            raise ValueError("restoring changed a generation")
        print(case, "saved and restored", len(result), "bytes", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path, help="sea.fcs from check_shore.py without --refill")
    parser.add_argument("--case", choices=("wet", "dry"), action="append")
    args = parser.parse_args()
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
        check(source, data, package, dest, case)


if __name__ == "__main__":
    main()
