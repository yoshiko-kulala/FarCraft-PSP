"""Optional moving stress on the largest setting and a second batch comparison."""
from run import run
from metrics import log, compare, phases, write_csv
import sys

def prepare():
    for variant in ("me","cpu"):
        run(f"max-{variant}",variant,kind=2,side=17,far=2048,frames=180)
    run("max-async",kind=2,side=17,far=2048,frames=180,lock=False)
    for width in (1,2,8,16):
        run(f"move-{width}",kind=2,width=width,frames=180)

def results():
    samples=[]
    for width in (1,2,4,8,16):
        name="stress-me" if width==4 else f"move-{width}"
        r=phases(name,1,180)
        assert compare("stress-cpu",name)[3]==0
        samples.append([width,r[4],r[5],r[8],r[11],r[17],r[19],r[14]])
    write_csv("moving-batch","width ms sc_ms done wait_ms near far gaps",samples)
    rows=[]
    for name in ("max-cpu","max-me","max-async"):
        _,frames,end=log(name)
        diffs=compare("max-cpu",name)
        rows.append([name,diffs[2],diffs[3],diffs[4],end["chunks"],end["cpu"],end["far"],
                     end["scfar"],end["cancelled"],max(r["fill"] for r in frames),
                     frames[-1]["gaps"],frames[-1]["bytes"]])
    write_csv("max","variant frames changed pixels me cpu far scfar cancelled fill gaps bytes",rows)
    assert rows[1][2]==0
if __name__=="__main__":
    if "results" not in sys.argv:
        prepare()
    results()
