"""PPSSPP ONLY. Regenerate matched-camera tables from successful replays."""
import csv
import re
from bench import out,grid
from quality import compare
from stats import read,write,summary,export

systems=["oldcpu","oldme","cpu","me"]
def logs(n):
    lines=(out/(n+".log")).read_text(errors="replace").splitlines()
    rows=[l.split() for l in lines if l.startswith("LAB FRAME ")]
    assert all(int(r[2])==i for i,r in enumerate(rows))
    end=next(l for l in lines if l.startswith("LAB END "))
    return rows,{k:int(v) for k,v in re.findall(r"(\w+)=(\d+)",end)}

def table():
    results=[]
    for side,d in grid:
        ref=None
        for version in systems:
            n=f"{version}-{side}-{d}"
            rows,end=logs(n)
            assert (out/(n+".ok")).exists() and len(rows)==495
            path=[r[2:7] for r in rows]
            if ref is None:
                ref=path
            assert path==ref,n
            if not version.startswith("old"):
                data=read(n)
                assert all([r["x"],r["y"],r["z"],r["frame"]]==list(map(int,line[4:7]+[line[9]]))
                           for r,line in zip(data,rows,strict=True))
            steady=[r for i,r in enumerate(rows) if i not in (108,117,131)]
            assert not end["errors"] and not end["pending"] and end["sent"]==end["done"]
            # Input read to list finish + prep, followed by fence/HUD/blank/swap.
            q=summary(int(r[9]) for r in steady)
            sc=summary(int(r[8]) for r in steady)
            allq=summary(int(r[9]) for r in rows)
            last=[int(x) if i>=4 else 0 for i,x in enumerate(rows[-1])]
            results.append([version,side,d,*q,*sc,*allq,end["sent"],end["cpu"],end["chunks"],end["far"],end["scfar"],
                            end["fallback"],end["cancelled"],end["stale"],end["waste"],last[24],last[25],
                            sum(int(r[15]) for r in rows),max(int(r[30]) for r in rows),
                            round(last[20]/max(1,end["done"]),2),round(last[22]/max(1,last[23]),2),last[26],end["stack"]])
    base="mean median p95 p99 maximum".split()
    write("matrix",["version","side","distance"]+base+["sc_"+k for k in base]+["all_"+k for k in base]+
          "sent cpu near far scfar fallback cancel stale waste memory gaps fill backlog receive_us present_us oldest_us stack".split(),results)

def images(partial=False):
    pairs=[("oldcpu-13-512","oldme-13-512","original"),("cpu-13-512","me-13-512","final"),
           ("oldcpu-13-512","cpu-13-512","baseline-cpu"),("settle-cpu","settle-me","settle")]
    for s,d in grid:
        if (s,d)!=(13,512):
            pairs.append((f"cpu-{s}-{d}",f"me-{s}-{d}",f"near{s}-{d}"))
    pairs.extend(("draw-0",f"draw-{v}",f"draw{v}") for v in [2,8,16,64,80])
    pairs.append(("idle-0","idle-128","idle"))
    pairs.extend((f"lod-{d}-0",f"lod-{d}-4",f"rings{d}") for d in (512,1024,2048))
    rows=[]
    for a,b,key in pairs:
        paths=[out/(n+".ok") for n in [a,b]]
        if partial and not all(p.exists() for p in paths):
            continue
        sig="".join(p.read_text() for p in paths)
        cache=out/(key+".diff-key")
        saved=out/("diff-"+key+".csv")
        if cache.exists() and cache.read_text()==sig and saved.exists():
            with saved.open() as f:
                raw=list(csv.DictReader(f))
            counts=[sum(int(r[k]) for r in raw) for k in "full horizon middle foot center strong".split()]
            rows.append([key,len(raw),sum(int(r["full"])>0 for r in raw),*counts,int(raw[-1]["full"])])
        else:
            rows.append(compare(a,b,key))
            cache.write_text(sig)
    write("quality","name frames changed pixels horizon middle foot center strong last",rows)
    last=read("settle-me")[-1]
    assert last["active_out"]==last["queue"]==0
    with (out/"diff-settle.csv").open() as f:
        assert all(int(r["full"])==0 for r in list(csv.DictReader(f))[-30:])

def main():
    table()
    images()
    names=[p.stem for p in sorted(out.glob("*.bin")) if p.with_suffix(".ok").is_file()]
    write("quantiles","trial segment n metric mean median p95 p99 maximum",
          (r for name in names for r in export(name)))

if __name__=="__main__":
    main()
