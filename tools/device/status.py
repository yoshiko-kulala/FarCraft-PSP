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


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--live", action="store_true")
    args = parser.parse_args()
    print("USB", mode())
    if args.live:
        with Link() as link:
            for name in ("status", "info", "device_info", "memory_info", "get_exceptions",
                         "list_modules", "list_threads"):
                result = link.call("psp_" + name)
                for key in ("modules", "threads"):
                    if key in result:
                        result[key] = len(result[key])
                print(name, json.dumps(result))
