from bench import run
import sys

def trials(suite):
    if suite=="depth":
        for n in (2,1,3,4,8):
            run(f"q{n}",kind=2,n=180,slots=n,flags=1)
    if suite=="render":
        for flag in (0,8,16,64,32):
            run(f"ab{flag}",kind=2,n=180,slots=2,flags=1|flag)
    if suite=="settle":
        for v in ("cpu","me"):
            run("settle-"+v,v,kind=4,n=250)
    if suite=="quiet":
        for j in (1,2):
            for v in ("me","cpu"):
                run(f"quiet-{v}-{j}",v,flags=1)
if __name__=="__main__":
    for suite in sys.argv[1:]:
        trials(suite)
