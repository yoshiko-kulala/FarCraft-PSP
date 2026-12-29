"""Same PBP as the admission experiments, no capture in any of these runs."""
from sweep import trial, pool
cases=[dict(name=f"{k}-{ms}",opt=o,extra=ms,kind=w)
       for ms in [3,2,4,5,1] for k,o,w in [('post',19,0),('pre',3,0),('sleep',19,1)]
       if w or ms not in (3,1)]
cases += [dict(name='pre-sleep-3',opt=3,extra=3,kind=1),
          dict(name='verify-3',opt=19,extra=3),dict(name='verify-0',opt=3)]
pool(cases)
