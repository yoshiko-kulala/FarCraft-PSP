"""One supervised PSPLink play session. Start the bridge first. Never reset or retry."""
from datetime import datetime, timezone
import fcntl
import hashlib
import json
import os
from time import monotonic, sleep

from metrics import check_power, memory_snapshot
from run_benchmark import (LOCAL, ROOT, Link, check_idle, mode, modules, snapshot,
                           stage, verify)


def play(link, out, result, capture=False):
    history = []
    check_idle(link)
    check_power(link.call("psp_device_info"), history)
    size, free, largest = memory_snapshot(link.call("psp_memory_info"))
    if free < 16 << 20 or largest < 2 << 20:
        raise RuntimeError("insufficient free memory")
    result.update(partition_bytes=size, free_before=free, largest_before=largest)
    cursor = link.call("psp_get_logs", stream="stdout")["nextCursor"]
    start = monotonic()
    result["phase"] = "launch"
    uid = link.call("psp_launch", id="demo", timeout=18)["uid"]
    result["phase"] = "startup"
    deadline = start + 15
    power_at = start
    text = ""
    while True:
        now = monotonic()
        if now > deadline:
            raise TimeoutError(result["phase"])
        if now >= power_at:
            check_power(link.call("psp_device_info"), history)
            power_at = now + 1
        chunk = link.call("psp_get_logs", stream="stdout", cursor=cursor, timeout=4)
        cursor = chunk["nextCursor"]
        text += chunk["text"]
        if chunk["droppedBytes"] or len(text) > 16384:
            raise RuntimeError("lost output")
        if "FC POWER STOP" in text:
            raise RuntimeError("device power interlock")
        if result["phase"] == "startup" and "FC LINK READY" in text:
            result.update(phase="play", startup_ms=round((now-start)*1000))
            deadline = now + 32
            print("Ready. START, UP, X to exit. Automatic exit after 20 seconds.", flush=True)
            if capture:
                sleep(0.3)
                snapshot(link, out / "play.png")
        if "FC EXIT" in text:
            if result["phase"] != "play":
                raise RuntimeError("exit without startup")
            break
        sleep(.2)
    result["phase"] = "release"
    deadline = monotonic() + 6
    while True:
        _, final, block = memory_snapshot(link.call("psp_memory_info"), size)
        if uid not in modules(link) and final >= free and block >= largest:
            break
        if monotonic() >= deadline:
            raise RuntimeError("module or memory not released")
        sleep(.2)
    check_idle(link)
    check_power(link.call("psp_device_info"), history)
    result.update(phase="complete", free_after=final, largest_after=block, battery=history)


def main():
    if mode() != ["psplink"]:
        raise SystemExit("expected one PSPLink Type B device")
    os.umask(0o077)
    prx = verify(ROOT / "build/demo-psp", "farcraft-psp.prx")
    if prx != (ROOT / "build/demo/farcraft-psp.prx").read_bytes() or b"FC LINK READY" not in prx:
        raise ValueError("rebuild the PSPLink demo")
    out = ROOT / "results/profiles" / datetime.now(timezone.utc).strftime("play-%Y%m%dT%H%M%S%fZ")
    out.mkdir(parents=True)
    print(out, flush=True)
    result = dict(phase="stage", prx_sha256=hashlib.sha256(prx).hexdigest())
    try:
        with (LOCAL / "batch.lock").open("a") as batch:
            fcntl.flock(batch, fcntl.LOCK_EX | fcntl.LOCK_NB)
            with (LOCAL / "client.lock").open("a") as client:
                fcntl.flock(client, fcntl.LOCK_EX | fcntl.LOCK_NB)
                stage(prx, demo=True)
            with Link() as link:
                play(link, out, result, capture=True)
    finally:
        (out / "result.json").write_text(json.dumps(result, indent=2))
    print(result)


if __name__ == "__main__":
    main()
