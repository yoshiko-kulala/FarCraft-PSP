"""Headless only. Deliberately use an empty, per-run NAND."""
import os
import re
import subprocess
from pathlib import Path
from tempfile import TemporaryDirectory

out = Path(os.environ["OUTPUT"])
build = Path(os.environ["BUILD"])
exe = os.environ["HEADLESS"]


def check(name, program, cpu, expected, enabled=True, capture=False):
    with TemporaryDirectory(dir=build) as tmp:
        root = Path(tmp)
        for d in ["ms", "nand", "home"]:
            (root / d).mkdir()
        env = dict(os.environ, HOME=str(root / "home"))
        for key in ["CONFIG", "CACHE", "DATA", "STATE"]:
            env[f"XDG_{key}_HOME"] = str(root / "home" / key)
        cmd = [exe, f"--cpu={cpu}", "--log", "--loglevel=4", "--graphics=software",
               f"--memstick={root}/ms", f"--nand={root}/nand", "--timeout-wall=150",
               "--me-core" if enabled else "--me-core=false"]
        if capture:
            cmd.append(f"--screenshot-save={root}/screen.png")
        run = subprocess.run([*cmd, program], cwd=root, env=env, stdout=subprocess.PIPE,
                             stderr=subprocess.STDOUT, timeout=165)
        log = run.stdout.decode(errors="replace")
        (out / f"{name}.log").write_text(log)
        created = "Media Engine created," in log
        if enabled:
            valid = (run.returncode == 0 and created and "so no ME firmware" in log
                     and "sceKernelExitGame" in log and "SIGSEGV" not in log
                     and "ME FAIL" not in log and "E[ME]" not in log)
        else:
            # With no ME, HLE refuses user-mode reads of the reset register.
            valid = not created and "ME OK" not in log and "Kernel mode only" in log
        if not valid or not all(re.search(p, log, re.M) for p in expected):
            raise RuntimeError(f"{name}: inspect {name}.log")
        if capture:
            (out / f"{name}.png").write_bytes((root / "screen.png").read_bytes())
        print(name, "PASS")


if __name__ == "__main__":
    probe = build / "me-lab.prx"
    check("disabled", probe, "interpreter", ["SIGSEGV at bc10004c"], enabled=False)
    for mode in ["interpreter", "jit"]:
        check("probe-" + mode, probe, mode, [
            "^ME pass=1 core=1 id22=1 arrays=32 fp=380$",
            "^ME pass=2 core=1 id22=1 arrays=32 fp=636$",
            "^ME OK restart=1 stopped=2$"], capture=True)
    for mode in ["jit", "interpreter"]:
        check("rust-" + mode, build / "me-rust.prx", mode, [
            "^RUST ME core=1$", "^RUST ME OK jobs=44 mismatches=0 stopped=1$"])
    matrix = [f"^STREAM OK side={side} far={far} matched={n} cancelled={side}$"
              for side, counts in [(9, [589, 1093, 2869]), (13, [829, 1333, 3109]),
                                   (17, [1133, 1637, 3413])]
              for far, n in zip([256, 512, 1024], counts)]
    check("stream", build / "stream.prx", "jit", matrix + [
        "^RUST ME core=1$", "^STREAM cold jobs=530$", "^SC FALLBACK OK stale=1$",
        "^RUST ME OK jobs=44 mismatches=0 stopped=1$"], capture=True)
