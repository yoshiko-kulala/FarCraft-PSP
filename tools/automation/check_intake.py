"""Compare mining and scooping a player-placed water source in a fenced channel."""
import argparse
import hashlib
import os
from pathlib import Path
import secrets
import subprocess
from tempfile import TemporaryDirectory

from check_shore import LOAD, check_stage, check_pail_hint
from play_timing import parse_play, save_play
from run_benchmark import ROOT, LOCAL, verify


def stroke_starts(rows):
    # The initial save is the third generation of the channel trial.
    # Its three consecutive legs took 180, 204 and 276 ticks.
    start = 180 + 204 + 276
    if not rows or abs(rows[0]["tick"] - start) > 4:
        raise ValueError("unexpected starting tick")
    # START stays held for a few ticks while the pause menu closes.
    if any(r["buttons"] not in (0, 256, 512) and not (r["buttons"] == 8 and r["tick"] <= start + 7)
           for r in rows):
        raise ValueError("unexpected channel input")
    actions = []
    for key, expected in [(256, 48), (512, 135)]:
        held = [t - start for a, b in zip(rows, rows[1:]) if b["buttons"] == key
                for t in range(a["tick"], b["tick"])]
        if (len(held) != 36 or abs(held[0] - expected) > 3
                or held != list(range(held[0], held[0]+36))):
            raise ValueError(f"unexpected shoulder input {key} at {held}")
        actions.append(held[0])
    return actions


def run(path, rule):
    all_water = rule == "all"
    feature = "water-pail" if all_water else "sea-pail"
    suffix = "water-pail" if all_water else "pail"
    folder = ROOT / "build" / f"timing-ppsspp-shallows-4-shore-refill-{suffix}"
    verify(folder, "farcraft-psp.prx")
    package = (folder / "EBOOT.PBP").read_bytes()
    digest = hashlib.sha256(package).hexdigest()
    pc = ["cargo", "run", "--quiet", "--locked", "--manifest-path", ROOT / "engine/Cargo.toml",
          "--features", feature, "--example", "bucket", "--", "--placed"]
    scenario = path / "placed.fcs"
    subprocess.run([*pc, scenario], check=True)
    before = scenario.read_bytes()
    keys = LOAD + ",9.2:256:0.6,10.65:512:0.6,13:8:0.1,13.3:64:0.1,13.6:64:0.1," \
                  "13.9:64:0.1,14.2:16384:0.1,14.8:8:0.1,15.1:8:0.1,15.4:16:0.1,15.7:16384:0.1"
    shots = ",".join(f"{8.42+i/20:.2f}:{path}/frame-{i:03}.png" for i in range(90))
    log = path / "channel.log"
    print(feature, digest, flush=True)
    with TemporaryDirectory(dir=LOCAL) as tmp:
        home = Path(tmp)
        saves = home / "PSP/FARCRAFT_PREVIEW"
        saves.mkdir(parents=True)
        game = home / "EBOOT.PBP"
        game.write_bytes(package)
        a, b = saves / "A.FCS", saves / "B.FCS"
        a.write_bytes(before)
        with log.open("xb") as out:
            subprocess.run([LOCAL / "squashfs-root/bin/PPSSPPHeadless", "--graphics=software",
                            f"--memstick={home}", "--timeout-emulated=17", "--press="+keys,
                            "--screenshot-at="+shots, game], cwd=home, env=dict(os.environ, HOME=tmp),
                           stdout=out, stderr=subprocess.STDOUT, check=True, timeout=210)
        if (set(saves.glob("*.FCS")) != {a, b} or a.read_bytes() != before
                or (home / "PSP/FARCRAFT_DEV").exists()):
            raise ValueError("unexpected save slot or overwritten input")
        output = path / "recovered.fcs"
        output.write_bytes(b.read_bytes())
    trace = log.read_text()
    check_stage(trace, 4, True, rule)
    save_play(path, "channel", log.read_bytes(), "stable", digest)
    rows = [r for r in parse_play(trace, "stable") if r["segment"] == 2]
    if any(r["center_miss"] or r["rejected"] or r["fallback"] for r in rows):
        raise ValueError("missing terrain")
    left, right = stroke_starts(rows)
    subprocess.run([*pc, scenario, output, str(left), str(right)], check=True)
    if any(not (path / f"frame-{i:03}.png").exists() for i in range(90)):
        raise ValueError("missing channel screenshots")
    if all_water:
        for frame in (18, 24):
            rgb = subprocess.check_output(["ffmpeg", "-v", "error", "-threads", "1",
                                           "-i", path / f"frame-{frame:03}.png", "-vf",
                                           "crop=138:19:326:205", "-pix_fmt", "rgb24",
                                           "-f", "rawvideo", "-"], timeout=30)
            check_pail_hint(rgb, "USE EMPTY PAIL")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("rule", choices=("sea", "all"))
    args = parser.parse_args()
    os.umask(0o077)
    dest = ROOT / "results/screenshots" / f"intake-{secrets.token_hex(4)}"
    dest.mkdir()
    print(dest, flush=True)
    run(dest, args.rule)


if __name__ == "__main__":
    main()
