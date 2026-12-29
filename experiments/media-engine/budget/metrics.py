"""PPSSPP ONLY. All units in µs unless noted. The last 24 counters are nested."""
import csv,struct,statistics as st
from sweep import out, root
from stats import layout,fields,summary
more="""capacity transfer sky rim retire seam cache offload defer force cap installed ready bypass estimate workload batches checksum cadence predicted align yaw pitch guard""".split()
base=root/'results/parallel'
if not all((base/x).is_file() for x in ('columns-quiet.bin','columns-quiet.csv','fixed-cpu.rgba','columns-me.rgba','columns-quiet.log')):base=out/"reference"
def read(name):
    path=base/'columns-quiet.bin' if name=='base' else out/(name+'.bin')
    a=layout.iter_unpack(path.read_bytes())
    count=path.with_suffix('.aux').stat().st_size//(path.stat().st_size//layout.size)//4 if name!='base' else 24
    details=struct.Struct(f'<{count}I')
    b=details.iter_unpack(path.with_suffix('.aux').read_bytes()) if name!='base' else [[0]*24]*495
    rows=[]
    for r,t in zip(a,b,strict=True):
        assert sum(r[4:13])==r[13] and r[0]==len(rows)
        x=dict(zip(fields+more+"types covered water projected".split(),list(r)+list(t)+[0]*(28-count),strict=True))
        x['preblank']=x['frame']-x['swap']-x['vblank']
        x['active']=x['frame']-x['vblank']-x['ge_wait']-x['response_wait']
        x['fence']=x['ge_wait']+x['next']
        x['slow']=int(x['frame']>17000)
        rows.append(x)
    return rows
def normal(rows):
    return [r for r in rows if len(rows)!=495 or r['i'] not in (108,117,131)]
def write(name,header,rows):
    with (out/(name+'.csv')).open('w',newline='') as f:
        w=csv.writer(f)
        w.writerow(header.split() if isinstance(header,str) else header)
        w.writerows(rows)
def avg(a,k):
    return st.mean(r[k] for r in a)
def brief(n):
    a=normal(read(n));d=[r for r in a if 315<=r['i']<=346]
    if not d:d=a
    print(n,round(avg(a,'frame')),sum(r['slow']for r in a),[r['i']for r in a if r['slow']][:12],
          *[round(avg(d,k)) for k in 'apply sky transfer rim seam list ge_wait next workload preblank'.split()],a[-1]["queue"],sum(r['defer'] for r in a))
if __name__=='__main__':
    import sys
    for n in sys.argv[1:] or ['base']+[p.stem for p in sorted(out.glob('*.ok'))]:
        brief(n)
