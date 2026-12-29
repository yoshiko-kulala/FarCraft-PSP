"""USB mode check without probing the bridge unless explicitly requested."""
import argparse
import json
from pathlib import Path

from link import Link


def mode():
    devices = []
    for node in Path("/sys/bus/usb/devices").glob("*/idVendor"):
        try:
            if node.read_text().strip() == "054c":
                product = node.with_name("idProduct").read_text().strip()
                if product in ("0381", "01c9"):
                    devices.append({"0381": "storage", "01c9": "psplink"}[product])
        except FileNotFoundError:
            continue
    return devices


def observe(link, live=False):
    names = ("device_info", "memory_info", "get_exceptions")
    if live:
        names = ("status", "info", *names, "list_modules", "list_threads")
    for name in names:
        result = link.call("psp_" + name)
        for key in ("modules", "threads"):
            if key in result:
                result[key] = len(result[key])
        yield name, result


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    options = parser.add_mutually_exclusive_group()
    options.add_argument("--live", action="store_true")
    options.add_argument("--health", action="store_true",
                         help="only power, partition counters and exceptions, no module or thread lists")
    args = parser.parse_args()
    devices = mode()
    print("USB", devices)
    if args.live or args.health:
        if devices != ["psplink"]:
            raise SystemExit("expected one PSPLink Type B")
        with Link() as link:
            for name, result in observe(link, args.live):
                print(name, json.dumps(result))
