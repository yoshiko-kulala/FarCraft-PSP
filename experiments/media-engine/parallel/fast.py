"""ME-27. Keep the four-way benchmark separate from the subsequent culling trial."""
from bench import grid,run,out
from quality import compare
from stats import write
from concurrent.futures import ThreadPoolExecutor
import os

def trial(item):
    side,d,v=item
    base=f"{v}-{side}-{d}"
    label='fast-'+base
    run(label,v,side,d,slots=130 if d>=1024 else 2,flags=144)
    return compare(base,label,label)

if __name__=="__main__":
    order=[(s,d,v) for s,d in grid for v in ["me","cpu"]]
    with ThreadPoolExecutor(int(os.getenv('ME_RUNS','2'))) as pool:
        write("fast-quality","name frames changed pixels horizon middle foot center strong last",pool.map(trial,order))
    for v in ['me','cpu']:
        for d in [512,2048]:
            run(f"silent-{v}-{d}",v,13,d,slots=130 if d>=1024 else 2,flags=145)
