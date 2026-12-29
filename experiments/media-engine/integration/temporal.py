"""Report asynchronous visual differences using the same seed, input and camera path."""
from metrics import out, log, image, write_csv, compare
from PIL import ImageChops

def diff(a,b):
    r,g,b=ImageChops.difference(a,b).split()
    hist=ImageChops.lighter(r,ImageChops.lighter(g,b)).histogram()
    return sum(hist[1:]),sum(hist[32:])

def run():
    ref=log("tour-cpu")[1]
    test=log("async-tour")[1]
    series=[]
    peak=0
    # Skip overlays at top and bottom. Camera motion affects both timelines.
    crop=(0,36,480,234)
    with (out/"tour-cpu.rgba").open("rb") as f, (out/"async-tour.rgba").open("rb") as g:
        for i,(cpu,me) in enumerate(zip(ref,test,strict=True)):
            assert all(cpu[k]==me[k] for k in ("x","y","z","phase","i"))
            a,b=image(f,i+1).crop(crop),image(g,i+1).crop(crop)
            changed,strong=diff(a,b)
            tc,tm=(diff(a,old_a)[1],diff(b,old_b)[1]) if i else (0,0)
            if strong>peak:
                peak=strong
                for name,img in (("cpu",a),("async",b)):
                    img.save(out/f"PPSSPP_ONLY-peak-{name}.png")
                ImageChops.difference(a,b).save(out/"PPSSPP_ONLY-peak-diff.png")
            old_a,old_b=a,b
            series.append([i,me["phase"],cpu["fill"],me["fill"],changed,strong,tc,tm,tm-tc])
    write_csv("temporal","frame phase cpu_fill async_fill rgb strong cpu_change async_change excess",series)
    for phase in ("save","glide","dive","land"):
        part=[r for r in series if r[1]==phase]
        print(phase,len(part),sum(r[4]>0 for r in part),max(r[5] for r in part),max(r[8] for r in part),max(r[7] for r in part[1:]))
    summary=compare("tour-cpu","async-tour")
    print(summary)
    write_csv("async-rgb","cpu variant frames differing pixels",[summary])
if __name__=="__main__":
    run()
