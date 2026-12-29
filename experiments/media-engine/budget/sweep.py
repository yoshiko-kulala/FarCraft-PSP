"""PPSSPP ONLY. All trial names are unique within results/budget."""
from pathlib import Path
import sys,os
from concurrent.futures import ThreadPoolExecutor
sys.path.insert(0,str(Path(__file__).resolve().parent.parent/'parallel'))
import bench
root=bench.root
out=root/'results/budget'
out.mkdir(exist_ok=True,parents=True)
def trial(name,series='budget',v='me',d=512,policy=0,limit=4,opt=0,extra=0,kind=0,seed=7,draw=0,mode=0,n=0,capture=False,flags=144,slots=2,control=0,repeat=False):
    ext=bytes([policy,limit,opt,extra,kind,seed,draw,control,0,0])
    bench.run(name,v,13,d,mode,n,slots,flags+(not capture),repeat,
              directory=out,extension=ext,image=root/'build'/series)
def pool(cases):
    with ThreadPoolExecutor(int(os.getenv("ME_RUNS","2"))) as threads:
        list(threads.map(lambda args:trial(**args),cases))
def suite(part):
    if part=='cause':
        pool([dict(name=label,opt=o,extra=cost) for label,o,cost in [
            ('meter',0,0),('light',1,0),('sync-start',2,0),('light-sync',3,0),
            ('pre-1',3,1),('post-1',19,1),('post-3',19,3),('pre-3',3,3)]])
    elif part=='budget':
        pool([dict(name=f"p{p}-{k}",policy=p,limit=k,opt=2) for p in [1,2,3,4,5] for k in ([4] if p==1 else [1,2,3,4,6])])
if __name__=='__main__':
    for item in sys.argv[1:]:
        suite(item)
