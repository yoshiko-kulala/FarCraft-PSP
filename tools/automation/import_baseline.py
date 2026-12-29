"""Read only the expected output of the standalone PSP go build."""
import argparse
from datetime import datetime, timezone
import hashlib
import os
from pathlib import Path
import re

from run_benchmark import ROOT, git, parse, save, verify


def collect(game, output):
    prx = verify(output)
    if (game / "EBOOT.PBP").read_bytes() != (output / "EBOOT.PBP").read_bytes():
        raise ValueError("mounted PBP differs from standalone build")
    with (game / "RESULT.TXT").open("rb") as source:
        data = source.read(65537)
    if len(data) > 65536:
        raise ValueError("unexpected result length")
    text = data.decode("ascii")
    first = text.splitlines()[0]
    match = re.fullmatch(r"PV ([\w-]{1,20}) START ([\w-]{1,24}) ([a-f0-9]{12})", first)
    if not match or first.encode() not in prx:
        raise ValueError("incorrect run ID or binary")
    run, build, revision = match.groups()
    cache = (output / "CMakeCache.txt").read_text()
    duration = int(re.search(r"^PV_SECONDS:[^=]+=(\d+)$", cache, re.M)[1])
    row = parse(text, run, build, revision, duration)
    row.update(run_id=run, build_id=build, git=git("rev-parse", revision),
               imported_utc=datetime.now(timezone.utc).isoformat(), target="psp-xmb",
               language="cpp", profile="release", duration_s=duration, result="ok",
               capture=False, prx_sha256=hashlib.sha256(prx).hexdigest())
    return row, text


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("mount", type=Path)
    args = parser.parse_args()
    os.umask(0o077)
    row, raw = collect(args.mount / "PSP/GAME/PVPROBE", ROOT / "build/standalone")
    folder = ROOT / "results" / ("standalone-" + row["run_id"])
    dest = folder / row["run_id"]
    dest.mkdir(parents=True)
    (dest / "stdout.log").write_text(raw)
    save(folder, [row], 1)
    print(folder)
