"""ME-40. PPSSPP ONLY. Ordered external guard and overlap masks."""
from sweep import pool
pool([dict(name=f'rim-{d}'+suffix,series="rim",d=d,draw=96,slots=2 if d==512 else 130,opt=opt,extra=extra,capture=c)
      for suffix,opt,extra,c in [('',3,0,False),('-rgb',3,0,True),('-3',19,3,False)]
      for d in (2048,512,1024)])
