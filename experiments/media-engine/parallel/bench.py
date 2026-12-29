"""PPSSPP ONLY. Replays from dedicated, disposable memory sticks."""
import concurrent.futures as cf
import hashlib
import os
from pathlib import Path
import re
import subprocess
import tempfile
import sys
import time

root=Path(__file__).resolve().parents[3]
out=root/"results/parallel"
build=root/"build/parallel"
out.mkdir(parents=True,exist_ok=True)
distances=(256,512,1024,2048)
grid=[(r,f) for r in [13,9,17] for f in (512,1024,2048,256)]
def run(name,v="me",s=13,d=512,kind=0,n=0,slots=2,flags=0,repeat=False,*,extension=b"",directory=None,image=None):
    out=directory or globals()["out"]
    old=v.startswith("old")
    me=v.endswith("me")
    exe=(build/"base" if old else build/(image or os.getenv("ME_IMAGE",".")))/("PPSSPP_ONLY-"+("me" if me else "cpu"))/"EBOOT.PBP"
    plan=bytes([kind,s//2,distances.index(d),4,0,int(old and not me),0,n])
    if not old:
        plan+=bytes([slots,flags])
    plan+=extension
    signature=hashlib.sha256(exe.read_bytes()+plan).hexdigest()
    final=out/(name+".ok")
    if not repeat and final.exists() and final.read_text()==signature:
        return
    with tempfile.TemporaryDirectory(dir=build) as base:
        b=Path(base)
        for folder in ("ms/PSP","home","nand","tmp"):
            (b/folder).mkdir(parents=True)
        env=dict(os.environ,HOME=str(b/"home"),TMPDIR=str(b/"tmp"))
        for key in ("CONFIG","CACHE","DATA","STATE"):
            env[f"XDG_{key}_HOME"]=str(b/"home"/key)
        (b/"ms/FCPLAN.BIN").write_bytes(plan)
        cmd=[env["HEADLESS"],"--cpu=jit","--log","--loglevel=4","--graphics=software",
             f"--memstick={b}/ms",f"--nand={b}/nand","--timeout-wall=360",
             "--me-core" if me else "--me-core=false",str(exe)]
        start=time.monotonic()
        path=out/(name+".log")
        with path.open("wb") as f:
            p=subprocess.run(cmd,cwd=b,env=env,stdout=f,stderr=subprocess.STDOUT,timeout=390)
        msg=path.read_text(errors="replace")
        tail=[s for s in msg.splitlines() if s.startswith("LAB END")]
        if (p.returncode or not tail or "LAB FAIL" in msg or "SIGSEGV" in msg
                or "sceKernelExitGame" not in msg or "E[ME]" in msg
                or ("Media Engine created" in msg)!=me
                or f"PPSSPP ONLY core={int(me)}" not in msg):
            raise RuntimeError(name)
        keys={k:int(v) for k,v in re.findall(r"(\w+)=(\d+)",tail[-1])}
        assert keys["done"]==keys["sent"] and keys["stopped"] and not keys["pending"],name
        assert bool(keys["sent"])==me and not keys["errors"],name
        if kind==0:
            assert "LAB LOAD_OK" in msg and "landed=1" in msg,name
        frames=495 if kind==0 else (480 if kind==6 and n==0 else max(n,1))
        if not flags&1:
            raw=b/"ms/FCFRAMES.RAW"
            assert raw.stat().st_size==(frames+1)*512*272*4,name
            raw.replace(out/(name+".rgba"))
        if not old:
            data=b/"ms/FCSTATS.BIN"
            assert data.stat().st_size>frames*32,name
            data.replace(out/(name+".bin"))
        if extension:
            detail=b/"ms/FCTIMES.BIN"
            assert detail.stat().st_size in (frames*96,frames*112),name
            detail.replace(out/(name+".aux"))
        final.write_text(signature)
        print(name,round(time.monotonic()-start,2),tail[-1],flush=True)

def suite(v):
    runs=[]
    for s,d in grid:
        for variant in v:
            runs.append((f"{variant}-{s}-{d}",variant,s,d))
    with cf.ThreadPoolExecutor(max_workers=int(os.environ.get("ME_RUNS",2))) as pool:
        for _ in pool.map(lambda args:run(*args),runs):
            pass

if __name__=="__main__":
    suite(sys.argv[1:])
