"""Compare one-hour saves across source renewal builds, without a console."""
import argparse
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

ROOT = Path(__file__).resolve().parents[2]


def compare(folder, multiplayer):
    reference = {}
    for name, flags in (("base", []), ("renew", ["--features", "renew-sources"])):
        target = ROOT / ".local" / ("water-hour-" + name)
        subprocess.run(["cargo", "build", "--locked", "--release", "--manifest-path",
                        "engine/Cargo.toml", "--target-dir", target, "--example", "foundry",
                        "--example", "natural_trap", *flags], check=True, cwd=ROOT)
        for place, example, mode in (("den", "foundry", "--save-hour"),
                                     ("dark", "natural_trap", "--underground-hour"),
                                     ("deck", "natural_trap", "--raised-hour")):
            executable = target / "release/examples" / example
            path = folder / f"{name}-{place}.fcs"
            subprocess.run([executable, mode, path], check=True, cwd=ROOT)
            data = path.read_bytes()
            if not data or data != reference.setdefault(place, data):
                raise ValueError(f"renewal changed the final save for {place}")
            print(name, place, len(data), "bytes", flush=True)
            if multiplayer and example == "natural_trap":
                room = folder / f"{name}-{place}-room.fcs"
                room_mode = "--raised-room-hour" if place == "deck" else "--room-hour"
                subprocess.run([executable, room_mode, room], check=True, cwd=ROOT)
                if room.read_bytes() != data:
                    raise ValueError(f"four local players changed {place}")
    print("All one-hour saves match.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--room", action="store_true", help="Include simulated four-player natural traps")
    args = parser.parse_args()
    with TemporaryDirectory() as tmp:
        compare(Path(tmp), args.room)
