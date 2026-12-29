"""PPSSPP ONLY. Disjoint frame accounting and auxiliary subintervals."""
from bench import out
from statistics import mean, median
from math import ceil
import csv, struct

fields="""i x y z logic prepare visibility list next ge_wait hud vblank swap frame
submit collect apply copy response_wait copied writeback memory mesh_vertices vertex_refs triangles
draws indexed matrices textures visible sent done active_in active_out cpu near far scfar cancelled stale
fill gaps reused backpressure rejected depth prefetch queue""".split()
layout=struct.Struct("<Iiii44I")
assert len(fields)==48

def read(name):
    rows=[]
    for record in layout.iter_unpack((out/f"{name}.bin").read_bytes()):
        r=dict(zip(fields,record,strict=True))
        assert r["i"]==len(rows) and sum(record[4:13])==r["frame"],(name,r)
        rows.append(r)
    return rows

def summary(values):
    a=sorted(values)
    return [round(mean(a),3),median(a),a[ceil(.95*len(a))-1],a[ceil(.99*len(a))-1],max(a)]

def write(name,head,rows):
    with (out/f"{name}.csv").open("w",newline="") as f:
        w=csv.writer(f)
        w.writerow(head.split() if isinstance(head,str) else head)
        w.writerows(rows)

def export(name):
    rows=read(name)
    write(name,fields,[r.values() for r in rows])
    windows={"all":rows,"steady":[r for r in rows if len(rows)!=495 or r["i"] not in (108,117,131)]}
    if len(rows)==495:
        windows.update(build=rows[:60],walk=rows[60:108],world=rows[108:140],
                       glide=rows[140:315],dive=rows[315:467],land=rows[467:])
    return [[name,group,len(seq),k,*summary(r[k] for r in seq)]
            for group,seq in windows.items() for k in fields[4:]]

if __name__=="__main__":
    import sys
    write("quantiles","trial segment n metric mean median p95 p99 maximum",
          (r for name in sys.argv[1:] for r in export(name)))
