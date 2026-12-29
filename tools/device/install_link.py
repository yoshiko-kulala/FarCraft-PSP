"""Install into an unused directory on the mounted internal PSP go storage."""
import os
from pathlib import Path
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT / ".local/src/pspdev-psplinkusb/release"


def install(mount, baseline=False):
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
    if shutil.disk_usage(game).free < sum(p.stat().st_size for p in files) + 1024**2:
        raise SystemExit("空き容量が不足しています")
    dest = game / ("PVPROBE" if baseline else "PVLINK")
    dest.mkdir(exist_ok=False)
    for src in files:
        data = src.read_bytes()
        out = dest / src.name
        with out.open("xb") as f:
            f.write(data)
            f.flush()
            os.fsync(f.fileno())
        if out.read_bytes() != data:
            raise SystemExit(f"照合失敗 {src.name}")
        print("OK", src.name)


if __name__ == "__main__":
    if len(sys.argv) != 2 and sys.argv[2:] != ["--baseline"]:
        raise SystemExit("install_link.py MOUNTPOINT [--baseline]")
    install(sys.argv[1], len(sys.argv) == 3)
