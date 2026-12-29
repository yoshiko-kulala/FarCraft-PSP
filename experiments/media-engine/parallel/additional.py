"""Cross-check every additional build on the original path before comparing timings."""
from analysis import logs
from bench import out,grid
from stats import read,summary,write
from quality import compare
import sys

def check(partial=False):
    stats=[]
    for s,d in grid:
        for v in ['cpu','me']:
            n=f"{v}-{s}-{d}"
            new='fast-'+n
            if partial and not (out/(new+'.ok')).exists():
                continue
            raw,end=logs(new)
            assert [r[2:7] for r in raw]==[r[2:7] for r in logs(n)[0]]
            a,b=read(n),read(new)
            assert len(a)==len(b)==495
            assert all(r["gaps"]==r["rejected"]==0 for r in b)
            label=f'fast-rgb-{s}-{d}'
            # CPU geometry must be stable independently of worker completion order.
            if v=='cpu':
                label=new
                ref=n
            else:
                ref=f"cpu-{s}-{d}"
            dst=out/("diff-"+label+".csv")
            if not dst.exists() or dst.stat().st_mtime<max((out/(k+".rgba")).stat().st_mtime for k in (ref,new)):
                compare(ref,new,label)
            import csv
            with dst.open() as f:
                dif=list(csv.DictReader(f))
            assert len(dif)==496 and int(dif[-1]['full'])==0
            pixels=sum(int(r['full']) for r in dif)
            count=sum(int(r['full'])>0 for r in dif)
            if v=='cpu' and pixels:
                print("CPU discrepancy",n,pixels)
            row=[v,s,d,count,pixels,sum(int(r['center'])for r in dif),end["cancelled"],end["fallback"]]
            for sample in (a,b):
                rows=[r for r in sample if r['i'] not in (108,117,131)]
                row.extend(summary(r['frame'] for r in rows))
                row.extend(summary(r[k] for r in rows)[0] for k in ['prepare','visibility','list','ge_wait','draws','triangles'])
            stats.append(row)
    write('additional','version side distance changed pixels center cancel fallback '+
          ' '.join(prefix+k for prefix in ('before_','after_') for k in
                   'mean median p95 p99 max prepare visibility list ge_wait draws triangles'.split()),stats)

if __name__=='__main__':
    check('partial' in sys.argv)
