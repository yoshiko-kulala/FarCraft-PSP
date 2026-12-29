"""PPSSPP ONLY. RGB comparison, disjoint image bands, plus central ROI."""
from PIL import Image,ImageChops
from stats import write
from bench import out
import sys

stride=512*272*4
regions={"full":(0,0,480,272),"horizon":(0,0,480,91),"middle":(0,91,480,181),
         "foot":(0,181,480,272),"center":(160,91,320,181)}

def frame(f,i):
    f.seek(i*stride)
    return Image.frombytes("RGBA",(480,272),f.read(stride),"raw","RGBA",2048).convert("RGB")

def compare(a,b,label):
    size=(out/(a+".rgba")).stat().st_size
    assert size==(out/(b+".rgba")).stat().st_size and size%stride==0
    rows=[]
    with (out/(a+".rgba")).open("rb") as f,(out/(b+".rgba")).open("rb") as g:
        for i in range(size//stride):
            x,y=frame(f,i),frame(g,i)
            diff=ImageChops.difference(x,y)
            bbox=diff.getbbox()
            counts=[0]*6
            if bbox:
                r,s,t=diff.split()
                peak=ImageChops.lighter(r,ImageChops.lighter(s,t))
                counts=[sum(peak.crop(region).histogram()[1:]) for region in regions.values()]
                counts.append(sum(peak.histogram()[32:]))
                assert sum(counts[1:4])==counts[0]
            rows.append([i-1,*counts,*(bbox or (0,0,0,0))])
            if i==398 or i==size//stride-1:
                for name,img in [("cpu",x),("me",y),("diff",diff)]:
                    img.save(out/f"PPSSPP_ONLY-{label}-{i-1}-{name}.png")
    write("diff-"+label,"frame full horizon middle foot center strong x0 y0 x1 y1",rows)
    totals=[label,len(rows),sum(r[1]>0 for r in rows),*[sum(r[j] for r in rows) for j in range(1,7)],rows[-1][1]]
    print(*totals,flush=True)
    return totals

if __name__=="__main__":
    compare(*sys.argv[1:])
