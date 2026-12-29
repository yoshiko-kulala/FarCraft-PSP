"""PPSSPP ONLY. Verify coarse frustum + ordered bit scan against native RGB."""
from bench import run
from quality import compare
from stats import write
rows=[]
for d in (2048,512,1024):
    label=f"group-{d}"
    run(label,d=d,kind=2,n=180,slots=130)
    rows.append(compare(f"lod-{d}-0",label,label))
    assert rows[-1][2]==0
run("combined",flags=208,slots=130)
rows.append(compare("me-13-512","combined","combined"))
write("group-quality","name frames changed pixels horizon middle foot center strong last",rows)
