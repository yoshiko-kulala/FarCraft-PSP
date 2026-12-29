"""Check the offline report, captures and accounting without a live browser."""
from html.parser import HTMLParser
from bench import out
from stats import read
import csv
import subprocess

class Check(HTMLParser):
    def __init__(self):
        super().__init__()
        self.n=0
        self.script=''
        self.active=False
    def handle_starttag(self,tag,attrs):
        for k,path in attrs:
            if k in ['href','src']:
                assert (out/path).is_file(),path
        self.n+=tag=='video'
        if tag=='script':
            self.active=True
    def handle_endtag(self,tag):
        if tag=='script':
            self.active=False
    def handle_data(self,s):
        if self.active:
            self.script+=s
def rows(name):
    with (out/(name+'.csv')).open() as f:
        return list(csv.DictReader(f))

doc=Check()
doc.feed((out/'index.html').read_text())
assert doc.n==3 and 'function display()' in doc.script
for v in ['cpu','me']:
    for prefix in ['fixed','repeat']:
        assert (out/(prefix+'-quiet-'+v+'.ok')).exists()
    original=read("fixed-quiet-"+v)
    repeated=read("repeat-quiet-"+v)
    assert [r["frame"] for r in original]==[r["frame"] for r in repeated]
assert [r['frame'] for r in read('columns-quiet')]==[r['frame'] for r in read('columns-repeat')]
assert [int(r['pixels']) for r in rows('columns-quality')]==[0,4223]
assert len(rows('matrix'))==48 and len(rows('additional'))==24
assert len(rows('host-final'))==624
assert len(rows('quality'))==24
assert [int(r['pixels']) for r in rows('fixed-quality')]==[0,4223,0]
assert [int(r['pixels']) for r in rows('control-quality')]==[0,461]
for r in rows('matrix'):
    assert int(r['gaps'])==0 and int(r['stale'])==0
for n in ['columns-quiet','columns-repeat','columns-me','quiet-me-1','quiet-me-2','fixed-me','fixed-quiet-me','silent-me-2048','silent-me-512']:
    a=read(n)
    assert len(a)==495
    assert all(r['response_wait']==0 for r in a if r['i'] not in (108,117,131)),n
    assert not any(r['rejected'] or r['stale'] or r['gaps'] for r in a),n
for stem,count in [('pair',496),('delta',616),('range',355)]:
    path=out/('PPSSPP_ONLY-'+stem+'.mp4')
    n=subprocess.check_output(['ffprobe','-v','error','-count_frames','-select_streams','v:0','-show_entries','stream=nb_read_frames','-of','csv=p=0',str(path)])
    assert int(n)==count
print('PPSSPP ONLY   offline links / matrix / RGB / worker / decoded videos PASS')
