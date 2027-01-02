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


def check_trip(trace, motion, returning):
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
    if regions != expected:
        raise ValueError(f"wrong camp transitions {regions}")
    if motion[-1]["fallback"] or motion[-1]["pending"]:
        raise ValueError("terrain did not settle before saving")


def run(source, dest):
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
        for name, previous, current, seconds in (("home", b, a, 22), ("return", a, b, 10)):
            original = previous.read_bytes()
            trace, motion, totals = record_leg(mem, dest, name, digest, seconds, frequency=10)
            if previous.read_bytes() != original or set(saves.glob("*.FCS")) != {a, b}:
                raise ValueError("lost the previous save")
            data = current.read_bytes()
            (dest / (name + ".fcs")).write_bytes(data)
            check_trip(trace, motion, name == "return")
            totals["sha256"] = digest
            (dest / (name + "-active.json")).write_text(json.dumps(totals, indent=2)+"\n")
            print(name, len(data), "bytes", len(motion), "swaps", totals["center_miss"], "center misses", flush=True)
    if source.read_bytes() != meal:
        raise ValueError("meal save has changed")
    subprocess.run(["cargo", "run", "--quiet", "--locked", "--manifest-path", ROOT / "engine/Cargo.toml",
                    "--example", "first_tools", "--", "--camp", source, dest / "home.fcs", dest / "return.fcs"],
                   check=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path, help="meal.fcs from check_harvest.py --gear --case meal")
    args = parser.parse_args()
    os.umask(0o077)
    dest = ROOT / "results/screenshots" / f"camp-{secrets.token_hex(4)}"
    dest.mkdir()
    run(args.source.resolve(), dest)


if __name__ == "__main__":
    main()
