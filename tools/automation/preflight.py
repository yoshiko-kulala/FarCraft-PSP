"""Read-only PSPLink observations. Never launch, reset or change power settings."""
import argparse
from datetime import datetime, timezone
import json
import os
from time import sleep

from metrics import check_power, memory_snapshot
from run_benchmark import ROOT, Link, check_idle, mode, modules


def observe(link, history, expected):
    check_idle(link)
    power = link.call("psp_device_info")
    check_power(power, history)
    size, free, largest = memory_snapshot(link.call("psp_memory_info"), expected)
    return dict(utc=datetime.now(timezone.utc).isoformat(), partition_bytes=size,
                free_bytes=free, largest_bytes=largest, module_count=len(modules(link)),
                **{k: power[k] for k in ("cpuMHz", "busMHz", "externalPower", "charging",
                                        "batteryPercent", "batteryMillivolts", "batteryCelsius")})


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--boot", choices=["xmb", "after-reset", "unknown"], required=True,
                        help="operator-observed path, never triggers a reboot")
    parser.add_argument("--samples", type=int, choices=range(1, 7), default=3)
    args = parser.parse_args()
    if mode() != ["psplink"]:
        parser.error("expected a single USB Type B device")
    os.umask(0o077)
    folder = ROOT / "results/profiles"
    folder.mkdir(parents=True, exist_ok=True)
    path = folder / datetime.now(timezone.utc).strftime("power-%Y%m%dT%H%M%S%fZ.jsonl")
    history, expected = [], None
    with path.open("x") as out, Link() as link:
        for i in range(args.samples):
            if i:
                sleep(2)
            row = observe(link, history, expected)
            expected = row["partition_bytes"]
            line = json.dumps(dict(boot=args.boot, **row))
            print(line, flush=True)
            print(line, file=out, flush=True)
    print("Compare with the console indicator. Missing or constant samples do not verify charging.")


if __name__ == "__main__":
    main()
