"""Isolated cross-compile + offline audit. No loader, device or network calls."""

import argparse
from collections import Counter
import csv
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess

import legacy
from mips_check import Image, exercise, require

ROOT = Path(os.environ["ROOT"])
SRC = Path(os.environ["SRC"])
BUILD = Path(os.environ["B"])
OUT = Path(os.environ["OUT"])
PREVIOUS = ROOT / "build/hw/me41/build/reserve41/PPSSPP_ONLY-me"
LABEL = "NOT TESTED ON HARDWARE / DO NOT DEPLOY"
DIR = BUILD / "NOT_TESTED_ON_HARDWARE_DO_NOT_DEPLOY"
DIR.mkdir(exist_ok=True)
os.chdir(DIR)


def run(*argv):
    return subprocess.check_output(argv, text=True)


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def report(name, text):
    text = text.replace(str(ROOT) + "/", "")
    require("/home/" not in text and "/Users/" not in text, f"private path: {name}")
    (OUT / name).write_text(text.rstrip() + "\n")


def rust(dest, probes=False, flat=False):
    cargo = ["cargo", "rustc", "--lib", "--offline", "--locked", "--manifest-path", SRC / "Cargo.toml",
             "-Zbuild-std=core", "--release", "--target", "mipsel-sony-psp", "--message-format=json"]
    if probes:
        cargo += ["--features", "probes"]
    cargo += ["--", "--emit=obj"]
    if flat:
        cargo += ["-Ctarget-feature=+noabicalls"]
    files, warnings = [], []
    for line in run(*cargo).splitlines():
        msg = json.loads(line)
        if msg["reason"] == "compiler-message":
            warnings.append(msg["message"]["message"])
        if msg["reason"] == "compiler-artifact" and msg["target"]["name"] == "hw_transfer_check":
            files.extend(Path(p) for p in msg["filenames"] if p.endswith(".rlib"))
    lib, = files
    shutil.copyfile(lib.with_name(lib.stem.removeprefix("lib") + ".o"), dest)
    require(bool(warnings) == flat, warnings)
    return warnings


def inspect(path):
    image = Image(path)
    info = run("psp-readelf", "-hlSWAr", path)
    asm = run("psp-objdump", "-drC", path)
    symbols = run("psp-nm", "-SnC", path)
    unresolved = run("psp-nm", "-u", path).splitlines()
    report(path.name + ".txt", "\n".join([LABEL, info, symbols, asm]))
    return dict(sha256=sha(path), file_bytes=path.stat().st_size,
                flags=re.search(r"Flags:\s+([^\n]+)", info)[1], undefined=unresolved,
                relocations=dict(Counter(re.findall(r"\bR_MIPS_\w+", info))),
                sections=image.sections, entry=image.entry,
                allocated_section_bytes=sum(s["size"] for s in image.sections.values() if s["attr"] & 2),
                frame_adjustments=[int(n) for n in re.findall(r"addiu\s+sp,sp,-(\d+)", asm)])


def link_diagnostic():
    # No C in this test. Ask LLD for a relocatable output, never a game.
    args = ["cargo", "rustc", "--offline", "--locked", "--manifest-path", SRC / "Cargo.toml",
            "-Zbuild-std=core", "--release", "--target", "mipsel-sony-psp", "--message-format=json",
            "--bin", "symbols", "--features", "link-diagnostic", "--", "-Csave-temps", "-Clink-arg=-r"]
    messages = list(map(json.loads, run(*args).splitlines()))
    warning, = [m["message"]["message"] for m in messages if m["reason"] == "compiler-message"
                and "non-abicalls" in m["message"]["message"]]
    paths = re.search(r"rust-lld: (.+?): linking abicalls code with non-abicalls code (.+)", warning)
    require(paths and paths[2].endswith("symbols.rustc_link_symbols.rcgu.o"), "unexpected LLD diagnostic")
    for src, dest in zip(paths.groups(), ("symbols-code.o", "symbols-meta.o")):
        require(Path(src).resolve().is_relative_to(BUILD), "unexpected object path")
        shutil.copyfile(src, dest)
    linked, = [Path(m["filenames"][0]) for m in messages if m["reason"] == "compiler-artifact"
               and m["target"]["name"] == "symbols"]
    require("REL (Relocatable file)" in run("psp-readelf", "-h", linked), "unexpected executable")
    shutil.copyfile(linked, "symbols-combined.o")
    report("lld.txt", LABEL + "\n" + warning)


def probe_conventions():
    # Compiler snapshots, not universal register-allocation rules.
    for stem, lang, abi in (("rust-probes", "rust", "o32"), ("c-o32", "c", "o32"),
                            ("c-eabi", "c", "eabi32")):
        asm = run("psp-objdump", "-d", stem + ".o")

        def check(func, *evidence):
            body = asm.split(f"<{lang}_{func}>:", 1)[1].split("\n\n", 1)[0]
            require(all(s in body for s in evidence), (stem, func, "ABI changed"))

        if abi == "o32":
            check("six", "16(sp)", "20(sp)")
            check("mixed", "a1,$f", "a2,$f", "$f12")
            check("struct", "16(sp)", "a2,4(a0)", "a3,8(a0)")
        else:
            check("six", "t0,t1")
            check("mixed", "a0,$f", "$f13", "$f12")
            check("struct", "0(a1)", "4(a1)", "8(a1)", ",a2")


def compile_fixtures():
    run("gcc", "-O2", "-DNATIVE_LAYOUT_TEST", "-c", SRC / "probes.c", "-o", "native.o")
    run("rustc", "--edition=2021", "--test", SRC / "worker.rs", "--cfg", 'feature="probes"',
        "-C", "link-arg=native.o", "-o", "host-test")
    report("native.txt", "PC ONLY\n" + run("./host-test"))
    link_diagnostic()
    rust("worker.o")
    rust("rust-probes.o", probes=True)
    warning = rust("flat.o", probes=True, flat=True)
    require("noabicalls" in str(warning), warning)
    variants = {"c-eabi": ["-G0"], "c-o32": ["-mabi=32", "-G0"],
                "c-pic": ["-mabi=32", "-G0", "-mabicalls", "-fPIC"],
                "c-small": ["-mabi=32", "-G8"]}
    for name, flags in variants.items():
        run("psp-gcc", "-O2", "-ffreestanding", *flags, "-c", SRC / "probes.c", "-o", name + ".o")
    run("psp-gcc", "-mabi=32", "-G0", "-c", SRC / "relay.S", "-o", "relay.o")
    probe_conventions()
    objects = {p.name: inspect(p) for p in sorted(Path().glob("*.o")) if p.name != "native.o"}
    require("eabi32" in objects["c-eabi.o"]["flags"] and "o32" in objects["worker.o"]["flags"],
            "unexpected ABI")
    require(objects["c-small.o"]["relocations"].get("R_MIPS_GPREL16"), "missing gp test")
    require(objects["c-pic.o"]["relocations"].get("R_MIPS_CALL16"), "missing GOT test")
    meta = objects["symbols-meta.o"]
    require(not meta["allocated_section_bytes"] and "cpic" not in meta["flags"]
            and "cpic" in objects["symbols-code.o"]["flags"], "link helper changed")
    return objects, warning


def link_fixtures():
    links = {"worker": ["worker.o"], "relay": ["relay.o", "worker.o"],
             "mixed-eabi": ["rust-probes.o", "c-eabi.o"],
             "mixed-o32": ["rust-probes.o", "c-o32.o"],
             "mixed-pic": ["rust-probes.o", "c-pic.o"],
             "mixed-flat": ["flat.o", "c-o32.o"]}
    ledger, logs = {}, [LABEL]
    Path("warning.txt").write_text(LABEL + "\n")
    for name, objects in links.items():
        path = Path(name + ".elf")
        args = ["psp-ld", "-e", "0", "-T", SRC / "analysis.ld", "-o", path, *objects]
        linked = subprocess.run(args, capture_output=True, text=True)
        diagnostic = linked.stderr.replace(str(ROOT) + "/", "").strip()
        logs.extend([" ".join(map(str, args)), f"exit={linked.returncode}", diagnostic])
        ledger[name] = rec = dict(objects=objects, status=linked.returncode, diagnostic=diagnostic)
        if name == "mixed-eabi":
            require(linked.returncode and "ABI mismatch" in diagnostic and not path.exists(), diagnostic)
            continue
        require(not linked.returncode, diagnostic)
        if name == "mixed-o32":
            require("abicalls" in diagnostic, diagnostic)
        else:
            require(not diagnostic, diagnostic)
        run("psp-objcopy", "--add-section", ".warning=warning.txt",
            "--set-section-flags", ".warning=readonly,contents", path)
        path.chmod(0o600)
        require(LABEL.encode() in path.read_bytes(), "warning label")
        rec.update(inspect(path))
        loads = re.findall(r"^  LOAD\s+\S+\s+(0x[0-9a-f]+)\s+\S+\s+\S+\s+(0x[0-9a-f]+)",
                           run("psp-readelf", "-lW", path), re.M)
        require(loads and all(int(addr, 16) > 0 for addr, _ in loads), "entry must be unmapped")
        rec["load_bytes"] = sum(int(size, 16) for _, size in loads)
        require(not rec["entry"] and not rec["undefined"], path.name)
        rec.update(required_memory="解析用 ELF のみ。実機総量は未確定",
                   frame_bytes=192, startup="無効、エントリ 0", shutdown="未実装",
                   psplink="共存未確認", deploy=False, label=LABEL,
                   unverified=["実機 ABI", "再配置", "スタック余裕", "キャッシュ", "起動・終了"])
    report("link.txt", "\n".join(logs))
    return ledger


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--standalone", action="store_true", help="omit legacy PPSSPP ONLY image")
    args = parser.parse_args()
    tools = {tool: run(tool, "--version").splitlines()[0]
             for tool in ("rustc", "cargo", "gcc", "psp-gcc", "psp-ld", "psp-objdump", "psp-readelf", "psp-nm")}
    tree = {p.name: sha(p) for p in sorted(SRC.iterdir()) if p.is_file()}
    dirty = run("git", "-C", ROOT, "status", "--porcelain", "--", SRC).strip()
    revision = run("git", "-C", ROOT, "rev-parse", "HEAD").strip()
    last = run("git", "-C", ROOT, "log", "-1", "--format=%H", "--", SRC).strip()
    manifest = dict(label=LABEL, head=revision, changed=bool(dirty),
                    source_commit=None if dirty else last, sources=tree, tools=tools)
    spec = json.loads(run("rustc", "-Z", "unstable-options", "--target", "mipsel-sony-psp",
                          "--print", "target-spec-json"))
    manifest["target"] = {k: spec.get(k) for k in ("llvm-abiname", "features", "data-layout",
                                                   "relocation-model", "cpu", "llvm-target")}
    objects, warning = compile_fixtures()
    bins = link_fixtures()
    for rec in bins.values():
        rec.update(build_commit=None if dirty else revision, toolchain=tools)
    require(not bins["worker"]["relocations"], "worker relocation")
    require(re.fullmatch(r"00001000 [0-9a-f]+ T worker_step\s*", run("psp-nm", "-SnC", "worker.elf")),
            "extra symbols or changed entry")
    result = exercise(Image(Path("worker.elf")))
    with (OUT / "abi.csv").open("w", newline="") as stream:
        out = csv.writer(stream, lineterminator="\n")
        out.writerow(["ファイル", "ELF フラグ", "確保対象 B", "スタック減算 B", "再配置", "SHA-256", "注意"])
        for key, rec in [*objects.items(), *((k + ".elf", r) for k, r in bins.items() if not r["status"])]:
            out.writerow([key, rec["flags"], rec["allocated_section_bytes"], rec["frame_adjustments"],
                          rec["relocations"], rec["sha256"], LABEL])
    manifest.update(objects=objects, links=bins, worker=result, experimental_warning=warning)
    print("独立ワーカー", result)
    if not args.standalone:
        analysis = legacy.inspect(PREVIOUS, run, report)
        analysis["inputs"] = {k: sha(PREVIOUS / k) for k in ("worker.elf", "PPSSPP_ONLY.prx")}
        log = PREVIOUS.parents[2] / "results/reserve41/me-build.log"
        if log.exists():
            lines = log.read_text().splitlines()
            analysis["lld_non_abicalls"] = dict(Counter(
                Path(line.rsplit("non-abicalls code ", 1)[-1]).name
                for line in lines if "linking abicalls code with non-abicalls code " in line))
        manifest["me41"] = analysis
        print("PPSSPP ONLY", analysis)
    report("standalone.json" if args.standalone else "manifest.json",
           json.dumps(manifest, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
