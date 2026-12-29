"""PPSSPP ONLY. Serial replays with private saves, no device tools."""
from run import run
import sys

def suite(parts):
    if "tour" in parts:
        for variant in ("me", "cpu"):
            run("tour-" + variant, variant)
        run("async-tour", lock=False)
        run("split-tour", split=True)
    if "stress" in parts:
        for variant in ("me", "cpu"):
            run("stress-" + variant, variant, kind=2, frames=180)
        run("async-stress", kind=2, frames=180, lock=False, hud=True)
    if "range" in parts:
        for side in (9, 13, 17):
            for far in (256, 512, 1024, 2048):
                for variant in ("me", "cpu"):
                    run(f"r{side}-{far}-{variant}", variant, kind=1, side=side, far=far, frames=3)
    if "batch" in parts:
        for i in range(3):
            for width in (1, 2, 4, 8, 16):
                run(f"b{width}-{i}", kind=3, side=9, width=width)

if __name__ == "__main__":
    suite(sys.argv[1:] or ["tour", "stress", "range", "batch"])
