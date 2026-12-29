"""Play the normal seed-7 PBP twice. Use only an isolated emulated memory stick."""
import hashlib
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

        run("save", [(2.8, DOWN), (3.1, CROSS, 0.33), (3.6, R), (4, START), (4.3, DOWN),
                     (4.6, DOWN), (4.9, DOWN), (5.2, CROSS), (5.7, START), (6, START),
                     (6.3, UP), (6.6, CROSS)],
            [(2.6, "explore"), (3.9, "built"), (5.5, "saved"), (6.5, "exit")], 8)
        slot = root / "FARCRAFT_DEV/A.FCS"
        data = slot.read_bytes()
        if (len(data) != 82 or struct.unpack_from("<III", data, 4) != (1, 1, 7)
                or data[-5] != 10 or zlib.crc32(data[:-4]) != int.from_bytes(data[-4:], "little")):
            raise ValueError("expected one ember block")
        run("load", [(2.8, START), (3.1, DOWN), (3.4, DOWN), (3.7, DOWN), (4, DOWN),
                     (4.3, CROSS), (4.6, CROSS), (7.2, START), (7.8, START), (8.1, UP), (8.4, CROSS)],
            [(4.5, "confirm"), (7, "loaded"), (7.6, "restored")], 10)
        if slot.read_bytes() != data or (dest / "built.png").read_bytes() != (dest / "restored.png").read_bytes():
            raise ValueError("reloaded scene or slot differs")
        print("reload matches", flush=True)


if __name__ == "__main__":
    main()
