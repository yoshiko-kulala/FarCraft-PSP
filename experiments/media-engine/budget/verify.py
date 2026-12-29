"""PPSSPP ONLY. Validate the published comparisons and package a portable report."""
from analysis import out,table,read,normal,root,sumcol
from pathlib import Path
import json,hashlib,subprocess,zipfile,shutil,re
from html.parser import HTMLParser

def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()
def verify():
    s={r['trial']:r for r in table('performance') if r['phase']=='play'}
    exits={r['trial']:r for r in table('exit')}
    assert len(s)==97 and s.keys()==exits.keys(),len(s)
    assert len([k for k in s if re.fullmatch('p[1-5]-[1-6]',k)])==21
    for k in s:
        e=exits[k]
        assert e['errors']==e['pending']=='0' and e['stopped']=='1' and e['done']==e['sent']
        assert bool(int(e['core']))==bool(int(e['sent']))==(not k.startswith('cpu')),k
        assert int(s[k]['max_ready'])<=2 and int(s[k]['max_queue'])<=169,k
        assert int(s[k]['end_gaps'])==0,k
        assert int(s[k]['sum_rejected'])==0,k
    for k in ('shipping','shipping-3','perf','perf3','rim-512','rim-2048','light','light-sync','post-3','verify-3','verify-0'):
        r=s[k]
        assert r['n']=='492' and r['over17']=='0' and int(r['frame_p99'])<=16700,k
        assert r['max_response_wait']==r['end_queue']==r['end_guard']==r['end_stale']=='0',k
    for k in ('perf','perf3','shipping','shipping-3'):
        r=s[k]
        assert r['sum_fill']==s['base']['sum_fill'] and r['interval17']=='0',k
        assert int(r['sum_offload'])>0 and int(r['max_memory'])<=int(s['base']['max_memory'])+4096,k
    for k in ('shipping-3','post-3','verify-3'):
        assert min(r['workload'] for r in read(k))>=3000
    assert all(s[f'sleep-{i}']['sum_batches']=='0' for i in range(1,6))
    for key in ('pre','post'):
        for i in range(1,6):
            assert int(s[f'{key}-{i}']['sum_batches'])>0
    for seed in [7,73,91]:
        a=read(f'settle-{seed}')
        assert len(a)==480 and a[-1]['guard']==a[-1]['active_out']==a[-1]['queue']==0
        for ms in [0,3]:
            b=read(f'stress-{seed}-{ms}')
            assert all(all(x[k]==y[k] for k in ['x','y','z','yaw','pitch']) for x,y in zip(a[:250],b,strict=True))
    assert len(table('routes'))==140 and sumcol(table('routes'),'holes')==0
    assert len(table('components'))==1614
    rgb={r['test']:r for r in table('pixels')}
    for k in ('default','extra','stitch','shipping','shipping-extra','cpu-control'):
        assert rgb[k]['frames']=='496' and rgb[k]['changed']=='0',k
    # Compare the complete geometry counters, including the nine original misses.
    for n in ('light-sync','shipping','shipping-3'):
        for x,y in zip(normal(read('base')),normal(read(n)),strict=True):
            assert all(x[k]==y[k] for k in ('triangles','draws','vertex_refs','fill')), (n,x['i'])
    assert 'syscall_or_vfpu=0' in (out/'callgraph.txt').read_text()
    shots=out/'buttons'
    assert (shots/'PPSSPP_ONLY-me-built.png').is_file() and (shots/'PPSSPP_ONLY-me-restored.png').is_file()
    shutil.copyfile(root/'docs/research/me/budget.md',out/'README.md')
    class Links(HTMLParser):
        def handle_starttag(self,tag,attrs):
            for k,v in attrs:
                if k in ['src','href','poster'] and not v.startswith(('#','https://')):
                    assert (out/v).is_file(),v
    html=(out/'index.html').read_text()
    Links().feed(html)
    assert 'PPSSPP ONLY' in html and 'ME-41' in html
    # Run the self-contained timeline with a minimal DOM, including every slider position.
    if shutil.which('node'):
        script=html.split('<script>')[1].split('</script>')[0]
        dom="""const elements={'#scope':{value:'原因'},'#step':{value:345}}
const document={querySelector:k=>elements[k]??={},querySelectorAll:k=>[]}
"""
        checks="""
for(const k in groups){elements['#scope'].value=k
for(let n=0;n<495;n++){move.value=n;show()
if(/NaN|undefined/.test(elements['#lanes'].innerHTML))throw new Error('timeline')}}
"""
        subprocess.run(['node'],input=dom+script+checks,text=True,check=True)
    files=[out/f for f in ('index.html','README.md','callgraph.txt')]
    files+=sorted(out.glob('*.csv'))+sorted(shots.glob('PPSSPP_ONLY-*.png'))
    for stem in ('timing','range','rgb','final'):
        f=out/f'PPSSPP_ONLY-{stem}.mp4'
        streams=json.loads(subprocess.check_output(['ffprobe','-v','error','-count_frames','-threads','1','-show_streams','-of','json',str(f)]))['streams']
        assert len(streams)==1
        v=streams[0]
        assert (v['width'],v['height'],v['codec_name'],v['nb_read_frames'])==(1472,422,'h264','496')
        files.extend([f,*sorted(out.glob(f'PPSSPP_ONLY-{stem}-*.png'))])
    assert len(files)==len(set(files))
    sums=out/'SHA256SUMS'
    sums.write_text(''.join(f'{digest(f)}  {f.relative_to(out)}\n' for f in files))
    path=out/'PPSSPP_ONLY-report.zip'
    with zipfile.ZipFile(path,'w') as archive:
        for f in [*files,sums]:
            archive.write(f,f.relative_to(out),compress_type=zipfile.ZIP_STORED if f.suffix in ('.mp4','.png') else zipfile.ZIP_DEFLATED)
    with zipfile.ZipFile(path) as archive:
        assert archive.testzip() is None
        assert not any(Path(n).suffix.lower() in ('.log','.prx','.pbp','.bin','.rgba') for n in archive.namelist())
    print('PPSSPP ONLY',len(s),'replays',len(files)+1,'files',path.stat().st_size,'bytes',digest(path))
if __name__=='__main__':verify()
