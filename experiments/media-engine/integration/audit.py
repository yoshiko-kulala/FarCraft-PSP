"""Scope the compiled PPSSPP ONLY worker's direct calls and stack frames."""
from collections import defaultdict
from run import build, out, root
import re

def audit():
    binary = build / "PPSSPP_ONLY-me"
    code = (binary / "disassembly.txt").read_text()
    abi = (binary / "abi.txt").read_text()
    c_abi = (root / "build/me/abi.txt").read_text()
    assert "o32" in abi and "eabi32" in c_abi
    assert all(tag in data for data in (abi, c_abi)
               for tag in ("ELF32", "little endian", "mips2"))
    names = {}
    instructions = defaultdict(list)
    for line in code.splitlines():
        header = re.match(r"^([0-9a-f]+) <(.+)>:$", line)
        if header:
            current = int(header[1], 16)
            names[current] = header[2]
        elif re.match(r"^\s*[0-9a-f]+:\s+[0-9a-f]{8}\s+", line):
            instructions[current].append(line.split(None,2)[-1])
    entry = next(a for a, name in names.items() if name == "me_entry")
    edges, frames = defaultdict(set), {}
    guards, indirect, unknown, forbidden = set(), set(), set(), set()
    pending = [entry]
    while pending:
        a = pending.pop()
        if a in frames:
            continue
        frames[a] = 0
        if re.search(r"panic|bounds_check|slice.*fail|assert_failed|reserve|grow_|alloc_error|rust_alloc", names[a]):
            guards.add(a)
            continue
        for ins in instructions[a]:
            adjust = re.search(r"addiu\s+sp,sp,-(\d+)", ins)
            if adjust:
                frames[a] = max(frames[a],int(adjust[1]))
            call = re.match(r"(?:jal|j|bal|b)\s+([a-f0-9]+)\b", ins)
            if call:
                target = int(call[1],16)
                if target in names:
                    edges[a].add(target)
                    pending.append(target)
                elif not re.search(r"\+0x[0-9a-f]+>", ins):
                    unknown.add((a,ins))
            if ins.startswith("jalr") or (ins.startswith("jr") and not ins.endswith("ra")):
                indirect.add((a,ins))
            if ins.startswith(("syscall","v")):
                forbidden.add((a,ins))
    cycles = set()
    def depth(a,path):
        if a in path:
            cycles.add(a)
            return (0,[])
        size, rest = max([depth(b,path+[a]) for b in sorted(edges[a])] or [(0,[])])
        return size+frames[a],[a]+rest
    size, chain = depth(entry,[])
    summary = (f"PPSSPP ONLY   Rust O32 / C EABI32   functions={len(frames)} guards={len(guards)} "
               f"indirect={len(indirect)} unknown={len(unknown)} cycles={len(cycles)} "
               f"syscall_or_vfpu={len(forbidden)} stack_direct={size}")
    with (out/"callgraph.txt").open("w") as f:
        print(summary,file=f)
        print("Direct frame estimate, excluding guards and computed targets",file=f)
        print(" -> ".join(names[a] for a in chain),file=f)
        for a,ins in sorted(indirect|unknown|forbidden):
            print(names[a],ins,file=f)
        for a in sorted(frames):
            print(f"{a:08x} {frames[a]:4d}",names[a],"[boundary]" if a in guards else "",file=f)
            for b in sorted(edges[a]):
                print("    ->",names[b],file=f)
    print(summary)
    for tag in ("::Packet as", "::Terrain>::ground", "::Mesh>::append", "::Horizon>::generate"):
        assert any(tag in names[a] for a in frames),tag
    assert not forbidden
if __name__ == "__main__":
    audit()
