"""PPSSPP ONLY. Private per-run NAND, memory stick, frames and log."""
import os
import re
import subprocess
import tempfile
from pathlib import Path

root = Path(__file__).resolve().parents[3]
out = root / "results/integration"
build = root / "build/integration"
out.mkdir(parents=True, exist_ok=True)


def run(name, variant="me", kind=0, side=13, far=512, width=4, split=False, lock=True,
        hud=False, frames=0):
    enabled = variant == "me"
    program = build / f"PPSSPP_ONLY-{variant}" / "EBOOT.PBP"
    with tempfile.TemporaryDirectory(dir=build) as tmp:
        base = Path(tmp)
        for d in ("ms", "nand", "home", "tmp"):
            (base / d).mkdir()
        env = dict(os.environ, HOME=str(base/"home"), TMPDIR=str(base/"tmp"))
        for key in ("CONFIG", "CACHE", "DATA", "STATE"):
            env[f"XDG_{key}_HOME"] = str(base / "home" / key)
        cmd = [env["HEADLESS"], "--cpu=jit", "--log", "--loglevel=4", "--graphics=software",
               f"--memstick={base}/ms", f"--nand={base}/nand", "--timeout-wall=300",
               "--me-core" if enabled else "--me-core=false", str(program)]
        (base/"ms/FCPLAN.BIN").write_bytes(bytes([kind,side//2,[256,512,1024,2048].index(far),
                                                 width,split,lock,hud,frames]))
        path = out / f"{name}.log"
        with path.open("wb") as log:
            result = subprocess.run(cmd, cwd=base, env=env, stdout=log, stderr=subprocess.STDOUT,
                                    timeout=320)
        log = path.read_text(errors="replace")
        lines = [s for s in log.splitlines() if s.startswith("LAB ")]
        print(name, *lines[-2:], sep="\n", flush=True)
        if (result.returncode or "LAB END" not in log or "stopped=1" not in log
                or "sceKernelExitGame" not in log or "LAB FAIL" in log
                or "SIGSEGV" in log or "E[ME]" in log
                or ("Media Engine created" in log) != enabled
                or f"PPSSPP ONLY core={int(enabled)}" not in log):
            raise RuntimeError(f"check {name}.log")
        end = {k: int(v) for k, v in re.findall(r"(\w+)=(\d+)", lines[-1])}
        if (end["sent"] != end["done"] or end["pending"] or end["errors"]
                or bool(end["sent"]) != enabled or (enabled and not 0 < end["stack"] < 65536)
                or (enabled and (not end["cols"] or not end["far"]))
                or (enabled and not split and not end["chunks"])
                or (not enabled and not end["cpu"])
                or (kind == 0 and ("LAB LOAD_OK" not in log or "LAB WORLD" not in log))):
            raise RuntimeError(f"counters or state in {name}.log")
        raw = base / "ms/FCFRAMES.RAW"
        count = {0: 496, 3: 1}.get(kind, 1 + max(frames, 1))
        if raw.stat().st_size != count * 512 * 272 * 4:
            raise RuntimeError(f"capture length in {name}")
        raw.replace(out / f"{name}.rgba")
        return log


if __name__ == "__main__":
    run("smoke", kind=1, side=9, far=256, frames=8)
