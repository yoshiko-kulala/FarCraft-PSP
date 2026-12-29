"""Final build controls, including an independent 3 ms capture."""
from sweep import pool
pool([dict(name='shipping'+suffix,series='reserve41',opt=opt,extra=3,draw=96,capture=c)
      for suffix,opt,c in [('-3-rgb',19,True),('-pre3',3,False)]])
