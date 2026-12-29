"""CPU references for the two longer draw distances, matched camera and projection."""
from sweep import pool
pool([dict(name=f'cpu-{d}-rgb',series='reserve',v='cpu',opt=2,capture=True,d=d,slots=130)
      for d in (1024,2048)])
