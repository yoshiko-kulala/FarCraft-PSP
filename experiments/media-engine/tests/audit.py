"""Check the compiled probes. This is a scoped disassembly check, not a verifier."""
import collections
import os
from pathlib import Path
import re

build = Path(os.environ["BUILD"])


def body(file, symbol):
    text = (build / file).read_text()
    start = text.index(f"<{symbol}>:")
    return text[start:text.index("\n\n", start)]


def opcodes(code):
    return collections.Counter(re.findall(r"^\s*[0-9a-f]+:\s+[0-9a-f]{8}\s+(\S+)", code, re.M))


def require(ok, message):
    if not ok:
        raise RuntimeError(message)


c = opcodes(body("me-lab.asm", "worker"))
for name in ["mfc0", "sync", "mult", "cvt.s.w", "mul.s", "add.s"]:
    require(c[name], name)
for abi, filename in [("eabi32", "abi.txt"), ("o32", "rust-abi.txt")]:
    header = (build / filename).read_text()
    for tag in [abi, "ELF32", "little endian", "mips2"]:
        require(tag in header, tag)
    print(next(line.strip() for line in header.splitlines() if "Flags:" in line))
print("C worker", dict(c))
entry = body("me-rust.asm", "me_entry")
job = "<farcraft_me::worker::Task as farcraft_me::Job>::execute"
require(job in entry and "sync" in entry, "missing ME dispatch")
execute = body("me-rust.asm", job)
require("::generate>" in execute and "::append>" in execute, "missing terrain or mesh")
for symbol in ["me_entry", job, "<farcraft::terrain::Terrain>::ground",
               "<farcraft::terrain::Terrain>::column", "<farcraft::render::Mesh>::append"]:
    code = body("me-rust.asm", symbol)
    ins = opcodes(code)
    require(not any(op.startswith("v") or op == "syscall" for op in ins), symbol)
    print(symbol, sum(ins.values()), "instructions", sorted(ins))
print("Direct calls from execute")
for target in sorted(set(re.findall(r"\bjal\s+[a-f0-9]+ <(.+)>", execute))):
    print(target)
