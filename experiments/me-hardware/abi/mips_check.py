"""Offline, bounded MIPS integer test of *only* worker_step. No I/O opcodes."""

import random
import struct

MASK = 0xffffffff
BASE = 0x100
RETURN = 0xfffffffc


def require(yes, detail):
    if not yes:
        raise ValueError(detail)


class Image:
    def __init__(self, path):
        self.data = data = path.read_bytes()
        require(data[:6] == b"\x7fELF\x01\x01" and data[18:20] == b"\x08\0", "MIPS ELF32 LE")
        self.entry, _, table, self.flags = struct.unpack_from("<4I", data, 24)
        size, count, strings = struct.unpack_from("<3H", data, 46)
        require(size == 40, "section size")
        rows = [struct.unpack_from("<10I", data, table + size * i) for i in range(count)]
        self.sections = {}
        for name, kind, attr, addr, off, span, _, _, align, step in rows:
            start = rows[strings][4] + name
            key = data[start:data.index(0, start)].decode()
            self.sections[key] = dict(kind=kind, attr=attr, addr=addr, offset=off,
                                      size=span, align=align, step=step)

    def words(self, va, n, *, code=False):
        for s in self.sections.values():
            if (s["kind"] == 1 and s["attr"] & 2 and bool(s["attr"] & 4) == code
                    and s["addr"] <= va and va + n * 4 <= s["addr"] + s["size"]):
                return struct.unpack_from(f"<{n}I", self.data, s["offset"] + va - s["addr"])
        raise ValueError(f"unmapped: {va:x}, {n} words")


# Every executable word must be understood, even if not covered by test paths.
def decode(pc, ins):
    op = ins >> 26
    rs, rt, rd = ins >> 21 & 31, ins >> 16 & 31, ins >> 11 & 31
    imm = (ins & 65535) - (65536 if ins & 32768 else 0)
    if op == 0:
        if ins == 0x03e00008:
            return ("ret", 31, 0, 0, 0)
        if ins & 63 == 0 and rs == 0:
            op, imm = "sll", ins >> 6 & 31
        else:
            require(ins & 0x7ff in (33, 37), f"unknown SPECIAL at {pc:x}")
            op = "addu" if ins & 63 == 33 else "or"
    else:
        op = {4: "beq", 5: "bne", 9: "addiu", 11: "sltiu", 13: "ori",
              15: "lui", 35: "lw", 43: "sw"}.get(op)
        require(op is not None and (op != "lui" or rs == 0), f"unknown instruction at {pc:x}")
        rd = 0 if op in ("beq", "bne", "sw") else rt
    require({rs, rt, rd} <= set(range(16)), f"unexpected register at {pc:x}")
    return op, rs, rt, rd, imm


def step(program, addr, frame, generation, covered):
    r = [0] * 32
    r[4], r[5], r[31] = BASE, generation, RETURN
    pending = None
    for count in range(512):
        require(addr in program, f"unmapped PC {addr:x}")
        covered.add(addr)
        name, rs, rt, rd, imm = program[addr]
        a, b = r[rs], r[rt]
        branch = None
        value = 0
        if name == "ret":
            branch = a
        elif name in ("beq", "bne"):
            taken = (a == b) == (name == "beq")
            branch = addr + 4 + 4 * imm if taken else addr + 8
        elif name in ("lw", "sw"):
            off = ((a + imm) & MASK) - BASE
            require(off % 4 == 0 and 0 <= off < 192, "frame OOB")
            if name == "lw":
                value = frame[off // 4]
            else:
                require(off >= 128, "non-output store")
                frame[off // 4] = b
        elif name == "lui":
            value = imm << 16
        elif name == "ori":
            value = a | (imm & 65535)
        elif name == "addiu":
            value = a + imm
        elif name == "sltiu":
            value = int(a < (imm & MASK))
        elif name == "sll":
            value = b << imm
        elif name == "addu":
            value = a + b
        elif name == "or":
            value = a | b
        else:
            raise ValueError(name)
        if rd:
            r[rd] = value & MASK
        require(branch is None or pending is None, "nested delay slot")
        if pending == RETURN:
            require(addr - 4 in program and program[addr - 4][0] == "ret", "invalid return")
            return r[2], count + 1
        addr, pending = (pending if pending is not None else addr + 4), branch
    raise ValueError("instruction budget exceeded")


def exercise(image):
    text = image.sections[".text"]
    start, size = text["addr"], text["size"]
    require(image.entry == 0 and start == 0x1000 and size % 4 == 0, "analysis offsets")
    require(all(key in {".text", ".reginfo", ".MIPS.abiflags"} or
                (not s["attr"] & 2 or not s["size"]) for key, s in image.sections.items()),
            "new allocatable section")
    words = image.words(start, size // 4, code=True)
    program = {start + 4*i: decode(start + 4*i, w) for i, w in enumerate(words)}
    rng = random.Random(0x4342b98)
    covered = set()
    accepted = rejected = maximum = 0
    for n in [*range(18), 0x80000000, MASK]:
        for trial in range(64):
            data = [rng.getrandbits(32) for _ in range(48)]
            mode = trial % 8
            magic = 0x46434d45
            gen = 7 if mode else 0
            data[:3] = [magic ^ (mode == 1), gen, n]
            if mode == 3:
                data[3], data[16] = 1, MASK
            expected = data.copy()
            allowed = 1 <= n <= 16 and mode >= 3
            if allowed:
                for i in range(n):
                    expected[32+i] = (data[16+i] + data[3]) & MASK
                accepted += 1
            else:
                rejected += 1
            ret, steps = step(program, start, data, gen + (mode == 2), covered)
            require(ret == (n if allowed else 0) and expected == data, (n, trial))
            maximum = max(maximum, steps)
    require(len(covered) == len(program), "untested instructions")
    # syscall, COP1, jalr, jal, sp adjust, gp read must fail closed.
    bad = [0x0000000c, 0x46000000, 0x0320f809, 0x0c000400, 0x27bdfff8, 0x8f820000]
    for word in bad:
        try:
            decode(0, word)
        except ValueError:
            continue
        raise ValueError(f"accepted negative control {word:x}")
    return dict(text_bytes=size, instructions=len(program), covered=len(covered),
                accepted=accepted, rejected=rejected, max_steps=maximum,
                negative_controls=len(bad), frame_bytes=192, stack_frame_bytes=0)
