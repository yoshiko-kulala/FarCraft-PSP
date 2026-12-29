"""PPSSPP ONLY. Compare visible 480x272 RGB, excluding padding and alpha."""
from metrics import base,out,write,read
import quality, stats, csv, sys
stats.out=quality.out=out
def compare(a,b,key):
    path=out/('diff-'+key+'.csv')
    if path.is_file() and path.stat().st_mtime > max((out/(n+'.rgba')).stat().st_mtime for n in (a,b)):
        with path.open() as f:
            rows=[[int(x) for x in r] for r in list(csv.reader(f))[1:]]
        assert len(rows)==496 and rows[-1][0]==494
        return [key,len(rows),sum(r[1]>0 for r in rows),*[sum(r[j] for r in rows) for j in range(1,7)],rows[-1][1]]
    return quality.compare(a,b,key)

def run():
    reference=str(base/'columns-me')
    before=str(base/'fixed-cpu')
    pairs=[(reference,'ge-0','ge-control')]+[('ge-0',f'ge-{k}',f'draw-{k}') for k in [1,2,4,8,3,15]]
    pairs.extend([(reference,'perf-rgb','default'),('perf-rgb','perf3-rgb','extra'),
                  ('perf-rgb','packet-rgb','packet'),('cpu-rgb','perf-rgb','cpu'),
                  (before,'cpu-rgb','cpu-control'),('perf-rgb','stitch-rgb','stitch')])
    pairs+=[('perf-rgb',name+'-rgb',name) for name in ('balanced','extreme')]
    pairs+=[(name+'-rgb',f'rim-{d}-rgb',f'rim-{d}') for name,d in [('perf',512),('balanced',1024),('extreme',2048)]]
    pairs.append(('perf-rgb','shipping-rgb','shipping'))
    for d,tag in [(1024,'balanced'),(2048,'extreme')]:
        for name in (tag,'rim-'+str(d)):
            pairs.append((f'cpu-{d}-rgb',name+'-rgb','ref-'+name))
    pairs.append(('shipping-rgb','shipping-3-rgb','shipping-extra'))
    if 'partial' in sys.argv:
        pairs=[p for p in pairs if all((out/(n+'.rgba')).exists() for n in p[:2])]
    results=[[*compare(a,b,k),a.split('/')[-1],b.split('/')[-1]] for a,b,k in pairs]
    write('pixels','test frames changed pixels horizon middle foot center strong last first second',results)
    for row in results:
        if row[0] in ('default','extra','cpu-control','stitch'):
            assert row[2]==0,row
if __name__=='__main__':run()
