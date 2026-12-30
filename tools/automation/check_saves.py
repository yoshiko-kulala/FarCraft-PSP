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
            match = re.findall(r"^FC LIMIT (\d+)", out, flags=re.MULTILINE)
            if len(match) != 1 or not 655432 < int(match[0]) <= 2**21:
                raise ValueError("invalid save limit")
            return int(match[0])

        def check(path, seq):
            v = path.read_bytes()
            if (len(v) != 72 + 10*args.changes or v[:4] != b"FCPS"
                    or struct.unpack_from("<III", v, 4) != (1, seq, 7)
                    or struct.unpack_from("<I", v, 64)[0] != args.changes
                    or struct.unpack_from("<I", v, len(v)-4)[0] != zlib.crc32(v[:-4])):
                raise ValueError("invalid record")
            return v

        limit = run(1, "Empty", "Ok(1)")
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
        # A valid prefix catches an accidental read of a truncated file
        # as well as an implementation that treats all-zero files as foreign.
        large = third + bytes(limit + 1 - len(third))
        b.write_bytes(large)
        run(6, f"3 1 {args.changes} ", "Err(Protected)")
        if b.read_bytes() != large or a.read_bytes() != third:
            raise ValueError("oversized generation or valid backup was modified")
        print("protected oversized generation", len(large), "bytes", flush=True)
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
        fourth = check(b, 4)
        # An unsupported generation and a recognized but incomplete file
        # have different ownership rules. Try both file positions.
        future = bytearray(third)
        struct.pack_into("<I", future, 4, 3)
        struct.pack_into("<I", future, len(future)-4, zlib.crc32(future[:-4]))
        a.write_bytes(future)
        run(9, f"4 1 {args.changes} ", "Err(Protected)")
        if b.read_bytes() != fourth or a.read_bytes() != future:
            raise ValueError("forward version was replaced")
        a.write_bytes(third[:7])
        run(10, f"4 1 {args.changes} ", "Err(Protected)")
        if b.read_bytes() != fourth or a.read_bytes() != third[:7]:
            raise ValueError("incomplete version tag was replaced")
        a.write_bytes(third[:8])
        run(11, f"4 1 {args.changes} ", "Ok(5)")
        check(a, 5)
        if b.read_bytes() != fourth:
            raise ValueError("repair damaged the valid generation")
        # PPSSPP can report a directory masquerading as a missing file.
        # Keep both originals and test each position in the temporary stick.
        for n, path, other, seq in [(12, b, a, 5), (13, a, b, 4)]:
            before = other.read_bytes()
            saved = path.with_suffix(".original")
            path.rename(saved)
            path.mkdir()
            run(n, f"{seq} 1 {args.changes} ", "Err(Protected)")
            if ("FC RECOVERY Io" not in (dest / f"{n}.log").read_text(errors="replace")
                    or other.read_bytes() != before or list(path.iterdir())):
                raise ValueError("failed to preserve unreadable path or its backup")
            path.rmdir()
            saved.rename(path)


if __name__ == "__main__":
    main()
