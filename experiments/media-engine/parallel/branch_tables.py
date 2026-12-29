"""PPSSPP ONLY. Inspect switch tables in our own linked unrelocated worker."""
from bench import root, out
import sys
import re
import struct
import bisect

series=sys.argv[1] if len(sys.argv)>1 else "fixed"
folder=root/"build"/series/"PPSSPP_ONLY-me"
code=(folder/"disassembly.txt").read_text()
graph=(out/(series+"-audit.txt")).read_text()
assert 'grow_one' not in graph
elf=(folder/"PPSSPP_ONLY.prx").read_bytes()
assert elf[:6]==b"\x7fELF\x01\x01"
shoff,=struct.unpack_from("<I",elf,32)
size,n=struct.unpack_from("<HH",elf,46)
sections=[struct.unpack_from("<10I",elf,shoff+i*size) for i in range(n)]
def words(addr,length):
    for _,kind,flags,va,offset,span,*_ in sections:
        if kind==1 and flags&2 and not flags&4 and va<=addr and addr+4*length<=va+span:
            return struct.unpack_from(f"<{length}I",elf,offset+addr-va)
    raise ValueError(hex(addr))
funcs={}
for line in code.splitlines():
    header=re.match(r"^([0-9a-f]+) <(.+)>:$",line)
    if header:
        addr=int(header[1],16)
        funcs[addr]=[]
    elif re.match(r"^\s*[0-9a-f]+:\s+[0-9a-f]{8}\s+",line):
        funcs[addr].append(line.split(None,2)[-1])
bases=sorted(funcs)
evidence=[]
for address,func in re.findall(r"^([0-9a-f]{8}) +\d+ (.+)$",graph,re.M):
    start=int(address,16)
    for i,ins in enumerate(funcs[start]):
        if not re.fullmatch(r'jr\s+at',ins):
            continue
        window=' '.join(funcs[start][max(0,i-11):i])
        # Accept only this exact compiler idiom. Fail closed on new codegen.
        pattern=(r"sltiu\s+at,(\w+),(\d+) beqz\s+at,.*?sll\s+at,\1,0x2 "
                 r"lui\s+\1,(0x[0-9a-f]+) (?:lw\s+\w+,-?\d+\(sp\) )?"
                 r"addu\s+at,at,\1 lw\s+at,(-?\d+)\(at\)$")
        match=re.search(pattern,window)
        assert match,(func,window)
        length=int(match[2])
        va=(int(match[3],16)<<16)+int(match[4])
        targets=words(va,length)
        end=bases[bisect.bisect_right(bases,start)]
        assert all(start<=a<end and a%4==0 for a in targets)
        evidence.append(f"{func} range=[{start:x},{end:x}) table={va:x} count={length} internal={len(set(targets))}")
assert len(evidence)==int(re.search(r'indirect=(\d+)',graph)[1])
(out/('tables.txt' if series=='fixed' else series+'-tables.txt')).write_text('PPSSPP ONLY   before relocation\n'+'\n'.join(evidence)+'\n')
print(*evidence,sep='\n')
