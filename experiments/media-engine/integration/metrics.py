"""PPSSPP ONLY. Decode the visible 480x272 area and the matching guest counters."""
from run import out
import csv
import re
from PIL import Image, ImageChops
from statistics import median

keys = ("i phase x y z faces sc elapsed sent done cpu chunks far fill scfar cancelled fallback "
        "inflight busy_us wait_us screen_us screen_n bytes gaps oldest_us max_pending output "
        "peak_mesh queue").split()
area = 512*272*4

def decode(text):
    return {k:int(v) for k,v in re.findall(r"(\w+)=(\d+)",text)}

def log(name):
    lines = (out / f"{name}.log").read_text(errors="replace").splitlines()
    def find(label):
        return decode(next(s for s in lines if s.startswith("LAB "+label+" ")))
    rows = []
    for line in lines:
        if line.startswith("LAB FRAME "):
            row = dict(zip(keys,line.split()[2:],strict=True))
            rows.append({k:(v if k=="phase" else int(v)) for k,v in row.items()})
    last = find("END")
    assert last["sent"] == last["done"] and last["stopped"] and not last["errors"]
    assert len(rows)==find("PLAY")["frames"]
    return find("LOAD"),rows,last

def image(file,i):
    file.seek(i*area)
    return Image.frombytes("RGBA",(480,272),file.read(area),"raw","RGBA",512*4).convert("RGB")

def capture(name,i):
    with (out/f"{name}.rgba").open("rb") as f:
        return image(f,i)

def compare(a,b):
    ra,rb = (log(name)[1] for name in (a,b))
    assert [[r[k] for k in keys[:5]] for r in ra]==[[r[k] for k in keys[:5]] for r in rb]
    changed=0
    pixels=0
    frames=len(ra)+1
    with (out/f"{a}.rgba").open("rb") as x,(out/f"{b}.rgba").open("rb") as y:
        for i in range(frames):
            d=ImageChops.difference(image(x,i),image(y,i))
            if d.getbbox():
                changed+=1
                r,g,b1=d.split()
                pixels+=480*272-ImageChops.lighter(r,ImageChops.lighter(g,b1)).histogram()[0]
    return [a,b,frames,changed,pixels]

def write_csv(name,fields,data):
    with (out/f"{name}.csv").open("w",newline="") as f:
        w=csv.writer(f)
        w.writerow(fields.split())
        w.writerows(data)

def phases(name,first,last):
    load,rows,end = log(name)
    seq = rows[first:last]
    delta=lambda k:seq[-1][k]-rows[first-1][k]
    elapsed = sum(r["elapsed"] for r in seq)
    def avg(k,n):
        return round(delta(k)/delta(n)/1000,3) if delta(n) else 0
    return [name,first,last-1,len(seq),round(elapsed/1000,2),
            round(sum(r["sc"] for r in seq)/len(seq)/1000,3),
            round((delta("chunks")+delta("cpu"))*1e6/elapsed,2),
            round((delta("far")+delta("scfar"))*1e6/elapsed,2),
            delta("done"),avg("busy_us","done"),avg("screen_us","screen_n"),
            round(delta("wait_us")/1000,3),max(r["queue"] for r in seq),
            max(r["fill"] for r in seq),delta("gaps"),delta("fallback"),delta("cancelled"),
            delta("chunks"),delta("cpu"),delta("far"),delta("scfar"),delta("output")]

def measure():
    pairs = [("tour-cpu","tour-me"),("tour-cpu","split-tour"),("stress-cpu","stress-me")]
    ranges=[]
    for side in (9,13,17):
        for distance in (256,512,1024,2048):
            a,b=[f"r{side}-{distance}-{v}" for v in ("cpu","me")]
            pairs.append((a,b))
            cpu,me=log(a),log(b)
            assert me[2]["chunks"]==side**2 and me[2]["far"]==(distance//32+3)**2
            ranges.append([side,distance,me[2]["far"],cpu[0]["near_us"],me[0]["near_us"],
                           cpu[0]["far_us"],me[0]["far_us"],me[1][-1]["bytes"],
                           me[1][-1]["faces"],me[1][-1]["gaps"]])
    write_csv("ranges","side distance patches cpu_near me_near cpu_far me_far peak_bytes faces gaps",ranges)
    tests=[compare(*p) for p in pairs]
    write_csv("rgb","cpu variant frames differing pixels",tests)
    for item in tests:
        print(*item)
    batch=[]
    for w in (1,2,4,8,16):
        runs=[log(f"b{w}-{i}") for i in range(3)]
        times=[r[0]["far_us"] for r in runs]
        assert all(r[2]["far"]==361 for r in runs)
        jobs=runs[0][2]["done"]-81
        assert jobs==(361+w-1)//w
        batch.append([w,jobs,runs[0][0]["buffer"],median(times),*times])
    write_csv("batches","width jobs bytes median_us a b c",batch)
    names=("tour-cpu","split-tour","tour-me","async-tour","stress-cpu","stress-me","async-stress")
    windows=[]
    for name in names:
        load,rows,end = log(name)
        write_csv(name," ".join(keys),[r.values() for r in rows])
        if "stress" in name:
            for i in range(0,180,30):
                windows.append(phases(name,max(i,1),i+30))
        else:
            windows.extend([phases(name,140,315),phases(name,315,495)])
    write_csv("windows","name first last frames ms sc_ms near_s far_s done response_ms swap_ms wait_ms queue fill gaps fallback cancelled chunks cpu far scfar out_bytes",windows)
    assert not any(row[3] for row in tests), "inspect rgb.csv"
if __name__ == "__main__":
    measure()
