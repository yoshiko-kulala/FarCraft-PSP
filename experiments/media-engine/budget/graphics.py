"""One change per capture. Actual rendering and matching camera, PPSSPP ONLY."""
from sweep import pool
pool([dict(name=f"ge-{k}",series="flight",capture=True,opt=3,draw=k)
      for k in [0,2,1,4,8,3,15]]+
     [dict(name=f"ge-q{k}",series="flight",opt=3,draw=k)
      for k in [0,3,15]])
