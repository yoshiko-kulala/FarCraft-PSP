"""PPSSPP ONLY. Silent replay at 30 logical steps/s, independent of wall time."""
from contextlib import ExitStack
import subprocess
from PIL import Image, ImageChops, ImageDraw, ImageFont
from bench import out
from quality import frame
from stats import read

def font(size,face="DejaVuSans-Bold"):
    return ImageFont.truetype(face+".ttf",size)
heading,small,mono=font(15),font(13),font(13,"DejaVuSansMono")
ink="#ecf2fb"
cyan="#62e4c2"
amber="#ffd28c"

def highlight(x,y):
    r,g,b=ImageChops.difference(x,y).split()
    peak=ImageChops.lighter(r,ImageChops.lighter(g,b))
    diff=Image.merge("RGB",(peak.point(lambda p:min(255,p*10+95) if p else 0),
                            peak.point(lambda p:min(235,p*3+40) if p else 0),peak))
    return ImageChops.add(x.point(lambda p:p//6),diff),sum(peak.histogram()[1:])

def render(mode):
    names={"pair":["cpu-13-512","me-13-512"],
           "range":["me-13-"+str(d) for d in (512,1024,2048)],
           "delta":["oldcpu-13-512","oldme-13-512","cpu-13-512","me-13-512"]}[mode]
    labels={"pair":["CPU    /    reference","ME    /    asynchronous"],
            "range":["512 m","1,024 m","2,048 m"],
            "delta":["CPU    /    reference","ME-15    /    RGB difference","ME-26    /    RGB difference"]}[mode]
    stats=[read(n) for n in names if not n.startswith("old")]
    width=488*len(labels)+8
    target=out/("PPSSPP_ONLY-"+mode)
    cmd=["ffmpeg","-loglevel","error","-y","-f","rawvideo","-pix_fmt","rgb24","-s",f"{width}x378",
         "-framerate","30","-i","pipe:0","-an","-filter_threads","1","-c:v","libx264","-preset","veryfast",
         "-threads","2","-pix_fmt","yuv420p","-crf","15","-movflags","+faststart",str(target)+".mp4"]
    count=0
    with ExitStack() as stack:
        files=[stack.enter_context((out/(n+".rgba")).open("rb")) for n in names]
        enc=stack.enter_context(subprocess.Popen(cmd,stdin=subprocess.PIPE))
        for i in range(140 if mode=="range" else -1,495):
            images=[frame(f,i+1) for f in files]
            captions=[""]*len(labels)
            if mode=="delta":
                old,a=highlight(*images[:2])
                new,b=highlight(*images[2:])
                images=[images[2],old,new]
                captions=["Native 480 x 272    /    changed pixels highlighted",f"{a:,} pixels",f"{b:,} pixels"]
            elif i>=0:
                captions=[]
                for data in stats:
                    r=data[i]
                    captions.append(f"SC near {r['cpu']:>4}    ME near {r['near']:>4}    ME far {r['far']:>5}    Q {r['active_out']}")
            canvas=Image.new("RGB",(width,378),"#0c1522")
            draw=ImageDraw.Draw(canvas)
            draw.text((10,8),"FARCRAFT    /    PPSSPP ONLY",font=heading,fill=ink)
            title="LOGICAL REPLAY    30 Hz    /    13 x 13    /    "+(f"FRAME {i:03d}" if i>=0 else "TITLE")
            draw.text((width-10,10),title,font=mono,fill=cyan,anchor="ra")
            for j,src in enumerate(images):
                x=8+488*j
                draw.rectangle((x,35,x+479,63),fill="#192a3f")
                draw.text((x+9,40),labels[j],font=heading,fill=amber if mode=="delta" and j==1 else cyan)
                canvas.paste(src,(x,64))
                draw.text((x+6,345),captions[j],font=mono,fill=ink)
            draw.rectangle((8,370,8+(width-16)*(i+1)//495,372),fill=cyan)
            if i in (245,279,397):
                canvas.save(f"{target}-{i}.png")
            buf=canvas.tobytes()
            for _ in range(61 if mode=="delta" and i in (279,397) else 1):
                enc.stdin.write(buf)
                count+=1
        enc.stdin.close()
        assert enc.wait()==0
    info=subprocess.check_output(["ffprobe","-v","error","-select_streams","v:0","-show_entries","stream=nb_frames","-of","csv=p=0",f"{target}.mp4"])
    assert int(info)==count
    print(mode,count,flush=True)

if __name__=="__main__":
    for m in ["pair","delta","range"]:
        render(m)
