"""Replay the normal seed-7 PBP. Use only an isolated emulated memory stick."""
import hashlib
import argparse
import os
from pathlib import Path
import secrets
import struct
import subprocess
from tempfile import TemporaryDirectory
import zlib

from run_benchmark import LOCAL, ROOT, verify

START, UP, DOWN, CROSS, R = 8, 16, 64, 16384, 512


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--group", choices=("all","worlds","controls","night","physics","survival","race","foundry","rescue"), default="all")
    group = parser.parse_args().group
    os.umask(0o077)
    dest = ROOT / "results/screenshots" / f"demo-{secrets.token_hex(4)}"
    dest.mkdir(parents=True)
    print(dest, flush=True)
    with (dest / "build.log").open("wb") as log:
        subprocess.run([ROOT / "tools/setup/demo.sh", "7"], check=True, stdout=log, stderr=subprocess.STDOUT)
    pbp = ROOT / "build/demo/EBOOT.PBP"
    verify(pbp.parent.parent / "demo-ppsspp", "farcraft-psp.prx")
    if pbp.read_bytes() != (pbp.parent.parent / "demo-ppsspp/EBOOT.PBP").read_bytes():
        raise ValueError("copied PBP differs")
    print("PBP", hashlib.sha256(pbp.read_bytes()).hexdigest(), flush=True)
    with TemporaryDirectory(dir=LOCAL) as tmp:
        root = Path(tmp) / "PSP"
        root.mkdir()

        def run(name, buttons, screens, end):
            keys = ",".join(f"{t}:{k}:{length[0] if length else 0.1}" for t, k, *length in buttons)
            captures = ",".join(f"{t}:{dest}/{label}.png" for t, label in screens)
            cmd = [LOCAL / "squashfs-root/bin/PPSSPPHeadless", "--graphics=software", f"--memstick={tmp}",
                   f"--timeout-emulated={end}", f"--press={keys}", f"--screenshot-at={captures}", pbp]
            with (dest / f"{name}.log").open("wb") as log:
                subprocess.run(cmd, cwd=tmp, env=dict(os.environ, HOME=tmp), timeout=180, check=True,
                               stdout=log, stderr=subprocess.STDOUT)
            for _, label in screens:
                if not (dest / f"{label}.png").is_file():
                    raise ValueError(f"missing capture {label}")
            if b"FC EXIT" not in (dest / f"{name}.log").read_bytes():
                raise ValueError(f"no clean exit in {name}")
            print(name, "ok", flush=True)

        if group in ("all", "race"):
            run("race", [(2.8, START), (3.1, UP), (3.4, UP), (3.7, 4096, 0.32), (4.1, R, 4.9),
                         (9.1, START), (9.4, UP), (9.7, CROSS)],
                [(3.6, "race-menu"), (4.5, "race-start"), (8.9, "race-finish")], 11)
        if group in ("all", "rescue"):
            path = root / "FARCRAFT_DEV"
            path.mkdir(exist_ok=True)
            probe = ["cargo", "run", "--quiet", "--release", "--locked", "--manifest-path",
                     str(ROOT / "engine/Cargo.toml"), "--example", "rescue", "--", str(path / "C.FCS")]
            subprocess.run(probe, cwd=ROOT, check=True)
            run("rescue", [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN), (4, DOWN),
                            (4.3, 32), (4.6, CROSS), (4.9, CROSS), (8.4, START),
                            (13.0, START), (13.3, DOWN), (13.6, DOWN), (13.9, DOWN),
                            (14.2, CROSS), (14.8, START), (15.1, START), (15.4, UP), (15.7, CROSS)],
                [(8.2, "rescue-load"), (9, "descent"), (12.8, "respawn"), (14.6, "rescue-save")], 17)
            subprocess.run(probe + [str(path / "D.FCS")], cwd=ROOT, check=True)
            for name in ("C.FCS", "D.FCS"):
                (path / name).unlink()
        if group in ("all", "foundry"):
            path = root / "FARCRAFT_DEV"
            path.mkdir(exist_ok=True)
            probe = ["cargo", "run", "--quiet", "--release", "--locked", "--manifest-path",
                     str(ROOT / "engine/Cargo.toml"), "--example", "foundry", "--", str(path / "C.FCS")]
            subprocess.run(probe, cwd=ROOT, check=True)
            run("foundry", [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN), (4, DOWN),
                            (4.3, 32), (4.6, CROSS), (4.9, CROSS), (8.4, START),
                            (13.0, START), (13.3, DOWN), (13.6, DOWN), (13.9, DOWN),
                            (14.2, CROSS), (14.8, START), (15.1, START), (15.4, UP), (15.7, CROSS)],
                [(8.2, "works-load"), (9, "tower"), (12.8, "works"), (14.6, "works-save")], 17)
            subprocess.run(probe + [str(path / "D.FCS")], cwd=ROOT, check=True)
            for name in ("C.FCS", "D.FCS"):
                (path / name).unlink()
        if group in ("all", "physics"):
            path = root / "FARCRAFT_DEV"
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
        if group in ("all", "worlds"):
            worlds = [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN), (4, DOWN), (4.3, 32)]
            run("create", worlds + [(4.6, 4096), (4.9, 32768), (5.2, 32768), (8.7, CROSS),
                                    (9.2, START), (9.8, START), (10.1, UP), (10.4, CROSS)],
                [(5.1, "worlds"), (9, "island-saved"), (9.6, "island")], 12)
            base = root / "FARCRAFT_DEV"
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
        if group in ("all", "controls"):
            run("save", [(2.8, DOWN), (3.1, CROSS, 0.33), (3.6, R), (4, START), (4.3, DOWN),
                         (4.6, DOWN), (4.9, DOWN), (5.2, CROSS), (5.7, START), (6, START),
                         (6.3, UP), (6.6, CROSS)],
                [(1.1, "title"), (2.6, "explore"), (3.9, "built"), (5.5, "saved"), (6.5, "exit")], 8)
            slot = root / "FARCRAFT_DEV/A.FCS"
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
                        (4.4, START), (4.7, DOWN), (5, DOWN), (5.3, DOWN), (5.6, CROSS),
                        (6, START), (6.3, START), (6.6, UP), (6.9, CROSS)],
                [(3.9, "pack"), (4.3, "bar")], 8)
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
        if group in ("all", "night"):
            run("night", [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, R),
                         (4.0, START), (4.3, DOWN), (4.6, 1), (4.9, 64), (5.2, 32),
                         (5.5, 32), (5.8, CROSS), (6.1, CROSS, 0.33), (6.6, R),
                         (7.8, START), (8.1, UP), (8.4, CROSS)],
                [(2.6, "day"), (4.2, "night"), (5.7, "pearl"), (6.5, "shade"), (7.7, "lamp")], 10)
            if (dest / "day.png").read_bytes() == (dest / "night.png").read_bytes():
                raise ValueError("day and night should differ")

        if group in ("all", "survival"):
            run("survival", [(2.8, START), (3.1, DOWN), (3.4, 4096), (3.7, START), (4, DOWN),
                 (4.3, 32), (4.6, CROSS, 0.33), (5.2, 256, 0.30), (5.8, 1),
                 (6.1, R), (6.4, R), (6.7, R), (7, 32), (7.3, START),
                 (7.7, CROSS), (8, START), (8.3, DOWN), (8.6, DOWN), (8.9, DOWN),
                 (9.2, CROSS), (9.6, START), (9.9, START), (10.2, UP), (10.5, CROSS)],
                [(3.6, "style"), (5.35, "mining"), (6, "loot"), (7.55, "craft"), (9.5, "kept")], 12)
            data = (root / "FARCRAFT_DEV/A.FCS").read_bytes()
            n, = struct.unpack_from("<I", data, 64)
            at = 68 + 10*n
            if (not n or data[at] != 1 or data[at+5+1] != 47 or
                    struct.unpack_from("<H", data, at+5+9+2*47)[0] < 1):
                raise ValueError("expected collected turf crafted into seed")


if __name__ == "__main__":
    main()
