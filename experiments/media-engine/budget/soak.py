"""PPSSPP ONLY. Same stress input prefix and 264 stationary steps."""
from sweep import pool
pool([dict(name=f'settle-{s}',series='reserve41',mode=6,seed=s,n=0,draw=96,opt=19,extra=3)
      for s in (7,73,91)]+[dict(name='shipping'+suffix,series='reserve41',draw=96,opt=opt,extra=extra,capture=cap)
                         for suffix,opt,extra,cap in [('',3,0,False),('-3',19,3,False),('-rgb',3,0,True)]])
