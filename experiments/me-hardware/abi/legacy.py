"""Inspect the linked PPSSPP ONLY game image. Never execute or modify it."""

from collections import Counter, deque
from functools import lru_cache
import re

from mips_check import Image, require

# Same cutoff as ME-15/25, for a comparable first pass only.
GUARD = re.compile(r"panic|bounds_check|slice.*fail|assert_failed|reserve|grow_|alloc_error|rust_alloc")
RISK = {
    "panic": r"panic|slice.*fail|assert_failed",
    "bounds": r"bounds_check|slice.*fail",
    "alloc": r"reserve|grow_|alloc_error|rust_.*alloc|::allocate|::deallocate|^malloc|^free",
    "unwind": r"unwind|personality|rust_eh|catch_unwind",
    "copy": r"memcpy|memset|memmove",
    "builtin": r"compiler_builtins|^__(?:[a-z]+[sd]f\d|[a-z]+[sd]i\d)",
    "stub": r"^sce[A-Z]|^psp[A-Z]",
}
SWITCH = re.compile(
    r"sltiu\s+at,(\w+),(\d+) beqz\s+at,\S+ "
    r"(?:(?:nop|(?:addiu|li|lui|ori|sw|lw)\s+\S+) ){1,5}sll\s+at,\1,0x2 "
    r"lui\s+(\w+),(0x[0-9a-f]+) (?:lw\s+\w+,-?\d+\(\w+\) )?"
    r"addu\s+at,at,\3 lw\s+at,(-?\d+)\(at\)$")
BRANCH = {"b", "j", "jal", "bal", "bc1f", "bc1t", "beq", "beqz", "bgez",
          "bgtz", "blez", "bltz", "bne", "bnez"}


def parse(code):
    names, functions, owners = {}, {}, {}
    for line in code.splitlines():
        if m := re.match(r"^([0-9a-f]+) <(.+)>:$", line):
            start = int(m[1], 16)
            names[start] = m[2]
            functions[start] = []
        elif m := re.match(r"^\s*([0-9a-f]+):\s+[0-9a-f]{8}\s+(.+)", line):
            pc = int(m[1], 16)
            owners[pc] = start
            functions[start].append((pc, m[2].strip()))
    return names, functions, owners


def table(seq, idx, image, prx, owners, start):
    # Only classify the observed LLVM jump-table sequence. All destinations
    # must agree between images AND be instruction addresses of this function.
    window = " ".join(ins.split(" <")[0] for _, ins in seq[max(0, idx - 14):idx])
    match = SWITCH.search(window)
    if not match:
        return None
    count = int(match[2])
    addr = (int(match[4], 16) << 16) + int(match[5])
    targets = image.words(addr, count)
    require(targets == prx.words(addr, count), "ELF vs PRX switch")
    require(all(owners.get(t) == start and not t % 4 for t in targets), "switch escapes")
    return f"{addr:08x} count={count} distinct={len(set(targets))} " + " ".join(f"{t:x}" for t in targets)


def check_hypotheses(image, prx, owners, unresolved):
    # Additional ME-41 unwind dispatches. Values are plausible only if a
    # saved register or source byte retains its value along every path.
    candidates = [(0x86190, 0xa35f8, 47), (0x870d0, 0xa38a4, 4)]
    result = []
    for pc, base, count in candidates:
        if pc not in unresolved:
            continue
        targets = image.words(base, count)
        if (prx.words(base, count) == targets
                and all(owners.get(t) == owners[pc] and not t % 4 for t in targets)):
            result.append(f"{pc:08x} candidate={base:08x} count={count} distinct={len(set(targets))}")
    return result


def inspect(folder, run, report):
    elf = folder / "worker.elf"
    image = Image(elf)
    prx = Image(folder / "PPSSPP_ONLY.prx")
    names, funcs, owners = parse(run("psp-objdump", "-dzC", elf))
    n_undefined = len(run("psp-nm", "-u", elf).splitlines())
    require(len(owners)*4 == image.sections[".text"]["size"], "incomplete disassembly")
    require(image.words(0, len(owners), code=True) == prx.words(0, len(owners), code=True),
            "unrelocated .text changed")
    entry = next(k for k, v in names.items() if v == "me_entry")
    reloc = {}
    for line in run("psp-readelf", "-rW", elf).splitlines():
        if line.startswith("Relocation section") and ".rel.text" not in line:
            break
        fields = line.split()
        if len(fields) >= 5 and fields[2].startswith("R_MIPS"):
            reloc[int(fields[0], 16)] = fields[2], fields[4]
    require(reloc, "missing .rel.text")

    def walk(cutoff):
        pending = deque([entry])
        path, edges, frames = {entry: [entry]}, {}, {}
        stops, risks, issues = set(), Counter(), []
        kinds, refs, tables = Counter(), Counter(), []
        while pending:
            start = pending.popleft()
            frames[start] = 0
            edges[start] = set()
            if cutoff and GUARD.search(names[start]):
                stops.add(start)
                continue
            for kind, expr in RISK.items():
                if re.search(expr, names[start], re.I):
                    risks[kind] += 1
                    issues.append((kind, start, start, names[start]))
            seq = funcs[start]
            for idx, (pc, ins) in enumerate(seq):
                parts = ins.split(None, 1)
                op = parts[0]
                args = parts[1] if len(parts) > 1 else ""
                kinds["instructions"] += 1

                def issue(kind):
                    kinds[kind] += 1
                    issues.append((kind, start, pc, ins))

                if pc in reloc:
                    how, sym = reloc[pc]
                    if how != "R_MIPS_26":
                        refs[(how, sym)] += 1
                if op == "addiu" and args.startswith("sp,sp,"):
                    frames[start] += max(0, -int(args.split(",")[2]))
                elif args.startswith("sp,") and op not in {"sw", "sb", "sh"} and op not in BRANCH:
                    issue("variable_sp")
                if op in BRANCH:
                    dest = int(args.split()[0].split(",")[-1], 16)
                    target = owners.get(dest)
                    if target is None:
                        issue("external")
                    elif start != target or (op in {"jal", "bal"} and dest == start):
                        edges[start].add(target)
                        if target not in path:
                            path[target] = path[start] + [target]
                            pending.append(target)
                elif op == "jalr" or (op == "jr" and args != "ra"):
                    item = table(seq, idx, image, prx, owners, start) if ins.split() == ["jr", "at"] else None
                    if item:
                        tables.append(f"{pc:08x} {names[start]} table={item}")
                    else:
                        issue("indirect")
                if op.endswith(".s") or op.endswith(".w") or op.endswith(".d") or "c1" in op:
                    kinds["cop1"] += 1
                if op.startswith("v") or "c2" in op or op in {"syscall", ".word", "break", "teq"}:
                    issue(op)
                if re.search(r"\bgp\b", args.split("<")[0]):
                    kinds["gp"] += 1

        cycles, visiting = set(), set()

        @lru_cache(None)
        def depth(node):
            visiting.add(node)
            children = [(0, [])]
            for dst in sorted(edges[node]):
                if dst in visiting:
                    cycles.add((node, dst))
                else:
                    children.append(depth(dst))
            visiting.remove(node)
            size, trail = max(children)
            return frames[node] + size, [node] + trail

        size, trail = depth(entry)
        unresolved = {pc for kind, _, pc, ins in issues if kind == "indirect" and ins.split() == ["jr", "at"]}
        hints = check_hypotheses(image, prx, owners, unresolved)
        summary = dict(possible_tables=hints, functions=len(frames), cutoffs=len(stops), tables=len(tables),
                       back_edges=len(cycles), direct_frame_estimate=size, symbols=dict(risks),
                       instruction_counts=dict(kinds), relocations=sum(refs.values()))
        lines = ["PPSSPP ONLY, unrelocated. Guard cutoff = " + str(cutoff),
                 str(summary), "Direct chain (cycles and unresolved targets excluded)",
                 " -> ".join(names[k] for k in trail), "Tables", *tables, "Other relocations"]
        lines.extend(f"{how} {sym} {count}" for (how, sym), count in sorted(refs.items()))
        lines.extend(f"Cycle {a:x} -> {b:x}" for a, b in sorted(cycles))
        lines.append("Potential paths (whole-symbol reachability)")
        for kind, node, pc, ins in issues:
            lines.append(f"{pc:08x} {kind} {ins} via " + " -> ".join(names[k] for k in path[node]))
        lines.append("Function address, static frame, name, outgoing addresses")
        for node in sorted(frames):
            suffix = " [cutoff]" if node in stops else ""
            calls = " ".join(f"{k:08x}" for k in sorted(edges[node]))
            lines.append(f"{node:08x} {frames[node]:4} {names[node]}{suffix} -> {calls}")
        report("legacy-cut.txt" if cutoff else "legacy-full.txt", "\n".join(lines))
        return summary

    return dict(scope="PPSSPP ONLY", undefined=n_undefined,
                text_words=len(owners), cutoff=walk(True), expanded=walk(False))
