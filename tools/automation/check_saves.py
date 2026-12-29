"""Exercise the PSP file APIs with a disposable PPSSPP memory stick."""
import argparse
import os
from pathlib import Path
import re
import secrets
import struct
import subprocess
from tempfile import TemporaryDirectory
import zlib

from run_benchmark import LOCAL, ROOT, verify


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--changes", type=int, default=512)
    args = parser.parse_args()
    if not 0 <= args.changes <= 65536:
        parser.error("expected 0 to 65536 changes")
    os.umask(0o077)
    dest = ROOT / "results/profiles" / f"saves-{secrets.token_hex(4)}"
    dest.mkdir(parents=True)
    print(dest, flush=True)
    folder = ROOT / "build/save"
    with (dest / "build.log").open("wb") as log:
        subprocess.run([ROOT / "tools/setup/build.sh", "rust", "ppsspp", "1"],
                       env=dict(os.environ, FC_MODE="baseline", FC_SCENE="save", FC_SEED=str(args.changes)),
                       stdout=log, stderr=subprocess.STDOUT, check=True)
    verify(folder, "farcraft-psp.prx")
    with TemporaryDirectory(dir=LOCAL) as tmp:
        root = Path(tmp) / "PSP"
        root.mkdir()
        (Path(tmp) / "FC_TEST_ONLY").mkdir()
        a, b = [root / "FARCRAFT_DEV" / f"{s}.FCS" for s in "AB"]

        def run(i, load, write):
            proc = subprocess.run([LOCAL / "squashfs-root/bin/PPSSPPHeadless", "--graphics=software",
                                   f"--memstick={tmp}", folder / "EBOOT.PBP"], env=dict(os.environ, HOME=tmp),
                                  cwd=tmp, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=60)
            (dest / f"{i}.log").write_bytes(proc.stdout)
            out = proc.stdout.decode(errors="replace")
            print(i, re.findall(r'FC (?:LOAD|WRITE) [^\r\n]+', out), flush=True)
            if proc.returncode or f"FC LOAD {load}" not in out or f"FC WRITE {write} " not in out:
                raise ValueError(f"failed save round {i}")

        def check(path, seq):
            v = path.read_bytes()
            if (len(v) != 72 + 10*args.changes or v[:4] != b"FCPS"
                    or struct.unpack_from("<III", v, 4) != (1, seq, 7)
                    or struct.unpack_from("<I", v, 64)[0] != args.changes
                    or struct.unpack_from("<I", v, len(v)-4)[0] != zlib.crc32(v[:-4])):
                raise ValueError("invalid record")
            return v

        run(1, "Empty", "Ok(1)")
        first = check(a, 1)
        run(2, f"1 0 {args.changes} ", "Ok(2)")
        second = check(b, 2)
        b.write_bytes(second[:-13])
        run(3, f"1 1 {args.changes} ", "Ok(2)")
        if a.read_bytes() != first or check(b, 2) != second:
            raise ValueError("recovery changed the first or second record")
        run(4, f"2 0 {args.changes} ", "Ok(3)")
        third = check(a, 3)
        b.write_bytes(b"foreign")
        run(5, f"3 1 {args.changes} ", "Err(Protected)")
        if b.read_bytes() != b"foreign":
            raise ValueError("foreign data changed")
        check(a, 3)
        b.write_bytes(bytes(655433))
        run(6, f"3 1 {args.changes} ", "Err(Protected)")
        if b.stat().st_size != 655433:
            raise ValueError("oversized file was modified")
        branch = bytearray(third)
        struct.pack_into("<I", branch, 60, 188)
        struct.pack_into("<I", branch, len(branch) - 4, zlib.crc32(branch[:-4]))
        b.write_bytes(branch)
        run(7, f"3 2 {args.changes} ", "Err(Protected)")
        if check(a, 3) != third or check(b, 3) != branch:
            raise ValueError("different valid records with the same number were modified")
        b.write_bytes(third)
        run(8, f"3 0 {args.changes} ", "Ok(4)")
        if check(a, 3) != third:
            raise ValueError("original record lost when updating an exact duplicate")
        check(b, 4)


if __name__ == "__main__":
    main()
