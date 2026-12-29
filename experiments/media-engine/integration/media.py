"""Compose silent, frame-indexed game footage and instrument readouts from real swaps."""
from functools import lru_cache
import subprocess
from PIL import Image, ImageDraw, ImageFont
from metrics import out, log, image, capture

teal="#66ecc8"
amber="#ffd483"
light="#eff7fa"
dim="#9ab7c8"
night="#0c1b29"

@lru_cache(None)
def font(px,bold):
    return ImageFont.truetype("DejaVuSans-Bold.ttf" if bold else "DejaVuSansMono.ttf",px)

def text(canvas,x,y,label,size=18,color=light,bold=False):
    ImageDraw.Draw(canvas).text((x,y),label,font=font(size,bold),fill=color)

def board(w,h):
    return Image.new("RGB",(w,h),night)

def png(frame,name):
    frame.save(out/("PPSSPP_ONLY-"+name+".png"))

def screens():
    for name in ("tour-me","tour-cpu","async-tour"):
        for i in (0,45,95,110,120,245,387,490):
            png(capture(name,i),f"{name}-{i:03d}")
    png(capture("async-stress",135),"hud")
    for side in (9,13,17):
        for far in (256,512,1024,2048):
            png(capture(f"r{side}-{far}-me",3),f"{side}-{far}")
    grid=board(1504,1350)
    text(grid,16,14,"FARCRAFT    /    HORIZON",27,light,True)
    text(grid,1100,20,"PPSSPP ONLY   /   SEED 7   /   200 M",17,teal)
    for col,side in enumerate((9,13,17)):
        for row,far in enumerate((256,512,1024,2048)):
            x,y=16+496*col,62+320*row
            text(grid,x,y,f"{side} x {side}     /     {far} m",18,teal,True)
            text(grid,x+330,y+2,f"GRID {8 if far<=512 else 16:2d} m",16,dim)
            grid.paste(capture(f"r{side}-{far}-me",3),(x,y+31))
    png(grid,"ranges")

def movie(compare):
    label="comparison" if compare else "glide"
    width=1920 if compare else 960
    height=648
    name="tour-me" if compare else "async-tour"
    frames=log(name)[1]
    control=log("tour-cpu")[1]
    path=out/("PPSSPP_ONLY-"+label+".mp4")
    cmd=["ffmpeg","-hide_banner","-v","error","-y","-f","rawvideo","-pix_fmt","rgb24",
         "-video_size",f"{width}x{height}","-framerate","30","-i","pipe:0","-an",
         "-filter_threads","1","-threads","2","-c:v","libx264","-preset","veryfast",
         "-crf","16","-pix_fmt","yuv420p","-movflags","+faststart",str(path)]
    with (out/f"{name}.rgba").open("rb") as me,(out/"tour-cpu.rgba").open("rb") as cpu,\
            subprocess.Popen(cmd,stdin=subprocess.PIPE) as proc:
        for i in range(0 if compare else 141,len(frames)+1):
            canvas=board(width,height)
            r=frames[i-1] if i else dict.fromkeys(frames[0],0)
            phase=r["phase"].upper() if i else "TITLE"
            x=width-960
            def panel(source,x,title,color,stats):
                canvas.paste(image(source,i).resize((960,544),Image.Resampling.NEAREST),(x,48))
                text(canvas,x+17,10,title,22,color,True)
                text(canvas,x+568,13,f"PPSSPP ONLY   /   {phase:<7}   {i:03d} / 495",17,light)
                text(canvas,x+17,606,stats,19)
                draw=ImageDraw.Draw(canvas)
                draw.rectangle((x,644,x+int(959*i/495),647),fill=color)
            if compare:
                c=control[i-1] if i else r
                panel(cpu,0,"01   /   CPU REFERENCE",amber,
                      f"SC CHUNKS  {c['cpu']:03d}     FAR  {c['scfar']:04d}     VIEW  13 x 13  /  512 m     SEED  7")
            panel(me,x,"02   /   MEDIA ENGINE" if compare else "FARCRAFT   /   ASYNC ME",teal,
                  f"ME DONE  {r['done']:04d} / {r['sent']:04d}    CHUNKS  {r['chunks']:03d}    FAR  {r['far']:04d}    SC  {r['cpu']:02d}    Y  {r['y']:03d} m")
            if i==245:
                png(canvas,label)
            data=canvas.tobytes()
            for _ in range(30 if i==0 else 1):
                proc.stdin.write(data)
        proc.stdin.close()
        if proc.wait():
            raise RuntimeError("ffmpeg encoding failed")
    check=subprocess.check_output(["ffprobe","-v","error","-select_streams","v:0","-show_entries",
                                   "stream=nb_frames","-of","csv=p=0",str(path)])
    assert int(check)==(525 if compare else 355)
    print(path.name,check.decode().strip())

if __name__=="__main__":
    screens()
    movie(False)
    movie(True)
