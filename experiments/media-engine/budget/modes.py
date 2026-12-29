"""PPSSPP ONLY. Same 13x13 near field and the original 495-step replay."""
from sweep import pool
import sys

cases={
 "game":[dict(name=name+suffix,d=d,slots=slots,opt=opt,extra=extra,capture=bool(suffix))
         for suffix in ("","-rgb") for name,d,slots,opt,extra in
         [("perf",512,2,3,0),("perf3",512,2,19,3),("balanced",1024,130,3,0),("extreme",2048,130,3,0)]],
 "packet":[dict(name="packet"+suffix,draw=16,opt=3,capture=bool(suffix)) for suffix in ("","-rgb")],
 "cpu":[dict(name="cpu"+suffix,v="cpu",opt=2,capture=bool(suffix)) for suffix in ("","-rgb")],
 "stress":[dict(name=f"stress-{seed}-{ms}",mode=6,n=250,seed=seed,opt=19,extra=ms)
          for seed in (7,73,91) for ms in (0,3)],
 "extra":[dict(name=name+'3',d=d,opt=19,extra=3,slots=130) for name,d in [("balanced",1024),("extreme",2048)]]
}
pool([dict(series="reserve",**case) for group in sys.argv[1:] or cases for case in cases[group]])
