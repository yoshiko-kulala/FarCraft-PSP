"""Install into an unused directory on the mounted internal PSP go storage."""
import argparse
import os
from pathlib import Path
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT / ".local/src/pspdev-psplinkusb/release"


def demo_pbp():
    sys.path.insert(0, str(ROOT / "tools/automation"))
    from run_benchmark import verify
    folder = ROOT / "build/demo-ppsspp"
    verify(folder, "farcraft-psp.prx")
    src = ROOT / "build/demo/EBOOT.PBP"
    data = src.read_bytes()
    if data != (folder / "EBOOT.PBP").read_bytes() or b"FarCraft PSP\0" not in data[:512]:
        raise ValueError("通常版と転送用 PBP が一致しません")
    return src


def copy_new(game, name, files):
    contents = [(src.name, src.read_bytes()) for src in files]
    if shutil.disk_usage(game).free < sum(len(data) for _, data in contents) + 1024**2:
        raise SystemExit("空き容量が不足しています")
    dest = game / name
    dest.mkdir(exist_ok=False)
    for filename, data in contents:
        out = dest / filename
        with out.open("xb") as f:
            f.write(data)
            f.flush()
            os.fsync(f.fileno())
        if out.read_bytes() != data:
            raise SystemExit(f"照合失敗 {filename}")
        print("OK", filename, len(data))


def install(mount, baseline=False, demo=False):
    mount = Path(mount).resolve(strict=True)
    device = subprocess.check_output(
        ["findmnt", "-rn", "-M", mount, "-t", "vfat", "-o", "SOURCE"], text=True
    ).strip()
    node = (Path("/sys/class/block") / Path(device).name).resolve(strict=True)
    model = (node.parent / "device/model").read_text().strip()
    ids = [(p.joinpath("idVendor").read_text().strip(), p.joinpath("idProduct").read_text().strip())
           for p in node.parents if p.joinpath("idVendor").is_file()]
    if ("054c", "0381") not in ids or model != '"PSP" SS':
        raise SystemExit("PSP go の内蔵ストレージを確認できません")
    game = mount / "PSP/GAME"
    if game.stat().st_dev != mount.stat().st_dev:
        raise SystemExit("別のファイルシステムです")
    files = [SOURCE / "psplink" / name for name in
             ("EBOOT.PBP", "psplink.prx", "psplink.ini", "psplink_user.prx",
              "usbhostfs.prx", "usbgdb.prx")] + [SOURCE / "LICENSE"]
    if baseline:
        files = [ROOT / "build/standalone/EBOOT.PBP"]
    if demo:
        files = [demo_pbp()]
    copy_new(game, "FARCRAFT" if demo else "PVPROBE" if baseline else "PVLINK", files)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("mount")
    kind = parser.add_mutually_exclusive_group()
    kind.add_argument("--baseline", action="store_true")
    kind.add_argument("--demo", action="store_true")
    args = parser.parse_args()
    install(args.mount, args.baseline, args.demo)
