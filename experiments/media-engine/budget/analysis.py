"""PPSSPP ONLY. One guest clock, aligned by replay step, times in microseconds."""
from metrics import *
import re
def table(file):
    with (out/(file+".csv")).open() as f:
        return list(csv.DictReader(f))
def stats_of(a):
    d={'n':len(a),'over17':sum(r['slow'] for r in a),
       'over34':sum(r['frame']>34000 for r in a),
       'interval17':sum(r['cadence']>17000 for r in a)}
    for k in 'frame preblank active cadence'.split():
        for field,v in zip('mean median p95 p99 max'.split(),summary(r[k] for r in a)):
            d[k+'_'+field]=v
    for k in 'logic prepare visibility list next ge_wait hud vblank swap submit collect apply copy response_wait capacity transfer sky rim retire seam cache offload defer force cap installed ready bypass estimate workload batches predicted fence triangles vertex_refs draws types covered water projected writeback copied'.split():
        d[k]=round(avg(a,k),3)
    for k in 'memory draws triangles queue guard ready active_out response_wait preblank'.split():
        d['max_'+k]=max(r[k] for r in a)
    for k in 'fill offload defer force batches rejected sent done reused'.split():
        d['sum_'+k]=sum(r[k] for r in a)
    for k in 'gaps stale queue near far guard cancelled cpu checksum'.split():
        d['end_'+k]=a[-1][k]
    d['align']=a[0]['align']
    return d

def export():
    baseline=read('base')
    assert [r['i'] for r in baseline if r['slow'] and r in normal(baseline)]==[0,315,316,317,318,320,340,343,345,346]
    for r,t in zip(baseline, csv.DictReader((base/'columns-quiet.csv').open()),strict=True):
        assert all(int(t[k])==r[k] for k in fields)
    stats=[];q=[]; logs=[]
    names=['base']+[p.stem for p in sorted(out.glob('*.ok'))]
    ref=read('light-sync')
    for trial in names:
        rows=read(trial)
        capture=int((out/(trial+'.rgba')).exists())
        for r in rows:
            # Correct for deliberate idle work only. GE and response waits are disjoint.
            if 'sleep' in trial:r['active']-=r['workload']
            if len(rows)==495:
                for k in ('x','y','z') if trial=='base' else ('x','y','z','yaw','pitch'):
                    assert r[k]==ref[r['i']][k],(trial,k,r['i'])
        path=base/'columns-quiet.log' if trial=='base' else out/(trial+'.log')
        msg=path.read_text(errors='replace')
        end=next(x for x in msg.splitlines() if x.startswith("LAB END "))
        detail=dict(re.findall(r"(\w+)=(\d+)",end))
        assert detail['sent']==detail['done'] and int(detail['stopped'])==1 and not int(detail['errors'])
        logs.append(dict(trial=trial,core=int("Media Engine created" in msg),**detail))
        write("steps-"+trial,list(rows[0]),(r.values() for r in rows))
        steady=normal(rows)
        cases={'total':rows,'play':steady}
        if len(rows)==495:
            dive=rows[315:347]
            cases['dive']=dive
            if trial=='base':
                cases['hit']=[r for r in dive if not r['slow']]
                cases['miss']=[r for r in dive if r['slow']]
        else:
            cases['moving']=rows[:216]
            cases['stop']=rows[216:]
        for phase,a in cases.items():
            record=dict(trial=trial,capture=capture,phase=phase,**stats_of(a))
            if trial=='base':
                for k in ('cadence_mean','cadence_median','cadence_p95','cadence_p99','cadence_max','interval17','align'):
                    record[k]=''
            stats.append(record)
            for k in list(a[0])[4:]:
                if k not in ('checksum','yaw','pitch'):
                    q.append([trial,phase,k,*summary(r[k] for r in a)])
    write('performance',list(stats[0]),(r.values() for r in stats))
    write('exit',list(logs[0]),(r.values() for r in logs))
    write('quantiles','trial phase metric mean median p95 p99 max',q)
    for label,subset in [('policies',['sync-start','light-sync']+[n for n in names if re.match('p[1-5]-',n)]),
                         ('capacity',['light-sync']+[n for n in names if n.startswith(('post-','pre-','sleep-','verify-'))]),
                         ('render',[n for n in names if n.startswith(('ge-','packet','perf','balanced','extreme','stitch','rim-','shipping'))]),
                         ('stress',[n for n in names if n.startswith(('stress-','settle-'))])]:
        write(label,list(stats[0]),(r.values() for r in stats if r['trial'] in subset and r['phase']!='total'))
    parts='prepare apply sky capacity transfer rim retire seam cache list fence ge_wait preblank vblank frame slow triangles draws queue fill'.split()
    trials=['base','meter','sync-start','light','light-sync','pre-3','post-3']
    runs=[read(n) for n in trials]
    write('cause',['i']+[n+'_'+k for n in trials for k in parts],
          ([i]+[a[i][k] for a in runs for k in parts] for i in [0,*range(315,347)]))
    write('routes-summary','seed biome distance steps holes edits rejected cancel peak_backlog bytes',(
        [*key,sumcol(a,'n'),sumcol(a,'holes'),sumcol(a,'edits'),sumcol(a,'stale_rejected'),sumcol(a,'cancel'),
         max(int(r['queue']) for r in a),max(int(r['memory']) for r in a)] for key,a in routes().items()))
    results=[]
    for lit in ('false','true'):
        all_rows=[r for r in table('components') if r['lit']==lit]
        assert all_rows
        for k in list(all_rows[0])[4:]:
            results.append([lit,k,len(all_rows),sumcol(all_rows,k),*summary(int(r[k]) for r in all_rows)])
    write('component-stats','lit metric samples sum mean median p95 p99 max',results)
    print(len(names),'runs',len(q),'quantiles')
def sumcol(a,k):return sum(int(r[k]) for r in a)
def routes():
    groups={}
    for r in table('routes'):
        groups.setdefault((r['seed'],r['biome'],r['distance']),[]).append(r)
    assert len(groups)==14 and all(len(g)==10 and g[-1]['phase']=='settle' for g in groups.values())
    return groups
if __name__=='__main__':export()
