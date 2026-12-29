"""Cross-link inert research artifacts. No deployment step, firmware or transport."""
import csv
import hashlib
import json
from pathlib import Path
import re
import subprocess

src = Path(__file__).resolve().parent
root = src.parents[2]
out = root / "results/hw/candidates"
target = root / "build/hw/candidates/DO_NOT_DEPLOY"
out.mkdir(parents=True, exist_ok=True)
target.mkdir(parents=True, exist_ok=True)
label = "NOT TESTED ON HARDWARE / DO NOT DEPLOY"
(target / "README.txt").write_text(label + "\nT00 CPU ONLY. T01-T10 DISABLED. No ME loader.\n")


def run(*args):
    return subprocess.check_output(args, cwd=root, text=True).strip()


def sha(p):
    return hashlib.sha256(p.read_bytes()).hexdigest()


sdk = Path(run("psp-config", "--pspsdk-path"))
assert not run("git", "status", "--porcelain", "--", "experiments/me-hardware/candidate")
rev = run("git", "log", "-1", "--format=%H", "--", "experiments/me-hardware/candidate")
tool = run("psp-gcc", "--version").splitlines()[0]
tools = dict(gcc=tool, ld=run("psp-ld", "--version").splitlines()[0],
             script=sha(sdk/"lib/linkfile.prx"), exports=sha(sdk/"lib/prxexports.o"))
expected = {"sceKernel"+s for s in ("CreateThread", "StartThread", "DeleteThread",
                                   "DelayThread", "SelfStopUnloadModule", "ExitDeleteThread")}
records = []
for stage in range(11):
    name = f"HW-T{stage:02}"
    mode = "CPU_ONLY" if not stage else "DISABLED"
    folder = target / name
    folder.mkdir(exist_ok=True)
    base = folder / f"{name}_{mode}_DO_NOT_DEPLOY"
    elf, prx = base.with_suffix(".elf"), base.with_suffix(".prx")
    subprocess.run(["psp-gcc", "-Os", "-Wall", "-Wextra", "-Werror", "-G0", "-nostdlib",
                    "-ffreestanding", "-fno-builtin", "-fno-stack-protector", "-mno-abicalls",
                    "-fno-pic", "-I"+str(sdk/"include"), "-L"+str(sdk/"lib"),
                    "-Wl,--strip-debug", "-Wl,-q,-T"+str(sdk/"lib/linkfile.prx"), "-Wl,-zmax-page-size=128",
                    f"-DSTAGE={stage}", f'-DLABEL="{name}"', src / "entry.c",
                    sdk/"lib/prxexports.o", "-lpspmodinfo", "-lpspuser", "-o", elf], check=True, cwd=folder)
    if not stage:
        run("psp-fixup-imports", elf)
    run("psp-prxgen", elf, prx)
    symbols = run("psp-nm", "-n", elf)
    code = run("psp-objdump", "-d", elf)
    assert not run("psp-nm", "-u", elf)
    imports = sorted(set(re.findall(r"\bsce[A-Z]\w+", symbols)))
    assert set(imports) == (expected if stage == 0 else set()), imports
    assert not re.search(r"\b(syscall|cache|mtc0|mfc0|cfc0|sync)\b|\b(bfc0|bc10)\b", code)
    if stage:
        assert not re.search(r"\b(jal|jalr|sw|lw|sb|sh)\b", code)
    for exe in [elf, prx]:
        b = exe.read_bytes()
        assert label.encode() in b and name.encode() in b
        assert not any(p in b for p in [b"PPSSPP", b"emulator:", b"host0:", b"sceKernelExitGame", b"me_entry", b"/home/"])
        sections = []
        for line in run("psp-objdump", "-h", exe).splitlines():
            ls = line.split()
            if ls and ls[0].isdigit():
                sections.append([ls[1], int(ls[2], 16), int(ls[3], 16)])
        ph = run("psp-readelf", "-lW", exe)
        load = [(int(p[2],16), int(p[5],16)) for row in ph.splitlines()
                if (p:=row.split()) and p[0]=="LOAD"]
        assert load and sections
        mapped = max(addr+n for addr,n in load)-min(addr for addr,n in load)
        records.append(dict(stage=name, file=exe.name, status=label, mode=mode,
            sha256=sha(exe), commit=rev, source=sha(src/"entry.c"), tools=tools,
            bytes=len(b), load_span=mapped, extra_thread_stack=16384 if not stage else 0,
            sections=sections, imports=imports, segments=load, submit=False,
            entry="ユーザーPRX、専用スレッド" if not stage else "起動拒否のみ",
            exit="自己停止・解放要求1回" if not stage else "非常駐を要求",
            coexist="未解決", unknown="ローダ・親スレッドとカーネル消費量、終了・メモリ回復、Go/LME、PSPLink維持、ME起動・停止"))
    (folder / "audit.txt").write_text(label+"\n"+symbols+"\n"+code+"\n"+run("psp-readelf","-hASlrW",elf))
    print(name, mode, mapped, "B", len(imports), "imports")
(out/"manifest.json").write_text(json.dumps(records, ensure_ascii=False, indent=2)+"\n")
with (out/"artifacts.csv").open("w", newline="") as fh:
    w = csv.DictWriter(fh, fieldnames=records[0].keys())
    w.writeheader()
    w.writerows(records)
