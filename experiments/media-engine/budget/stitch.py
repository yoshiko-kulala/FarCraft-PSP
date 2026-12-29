"""Compare identical geometry under local and full rebuild. PPSSPP ONLY."""
from sweep import pool
pool([dict(name=n,series="stitch",draw=d,opt=o,extra=ms,capture=c)
      for n,d,o,ms,c in [("stitch",32,3,0,False),("stitch-rgb",32,3,0,True),
                         ("stitch-control",0,3,0,False),("stitch-pre",32,3,1,False)]])
