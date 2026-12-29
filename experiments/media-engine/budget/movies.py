"""Native, unscaled PPSSPP images and independent no-capture guest timings."""
from contextlib import ExitStack
import subprocess,sys
from PIL import Image,ImageDraw,ImageFont,ImageChops
from metrics import out,base,read
from quality import frame
from media import highlight
def font(face,n):return ImageFont.truetype('DejaVuSans'+face+'.ttf',n)
heading=font('-Bold',18)
small=font('Mono',14)
label=font('-Bold',13)
muted='#afc2cf'
ink='#f3faf9'
mint='#65edcd'
amber='#ffc477'
pink='#ff7685'
segments=[('logic','#9da6ff'),('prepare','#ffac79'),('visibility','#efe994'),('list','#70bcff'),
          ('next',mint),('ge_wait','#55778f'),('hud','#c5a5e7'),('vblank','#304454'),('swap','#a1bccb')]
def render(key):
    spec={'timing':(['base','perf','perf3'],['ME-29   /   reference','ME-37   /   skylight on ME','ME-37   /   CPU work +3 ms']),
          'final':(['base','shipping','shipping-3'],['ME-29   /   reference','ME-41   /   local seam updates','ME-41   /   CPU work +3 ms']),
          'range':(['rim-512','rim-1024','rim-2048'],['Performance     512 m','Balanced     1,024 m','Extreme     2,048 m']),
          'rgb':(['cpu','perf','perf'],['CPU   /   reference','ME   /   asynchronous','RGB   /   amplified difference'])}
    names,titles=spec[key]
    timing=[read(n) for n in names]
    dest=out/('PPSSPP_ONLY-'+key)
    w,h=1472,422
    command=['ffmpeg','-loglevel','error','-y','-f','rawvideo','-pix_fmt','rgb24','-s',f'{w}x{h}',
            '-framerate','30','-i','pipe:0','-an','-filter_threads','1','-c:v','libx264',
            '-preset','veryfast','-threads','2','-crf','15','-pix_fmt','yuv420p','-movflags','+faststart',str(dest)+'.mp4']
    with ExitStack() as stack:
        fs=[stack.enter_context((base/'columns-me.rgba' if n=='base' else out/(n+'-rgb.rgba')).open('rb')) for n in names[:2 if key=='rgb' else 3]]
        proc=stack.enter_context(subprocess.Popen(command,stdin=subprocess.PIPE))
        for i in range(-1,495):
            screen=Image.new('RGB',(w,h),'#08141e')
            t=ImageDraw.Draw(screen)
            t.text((9,8),'FARCRAFT    /    PPSSPP ONLY',font=heading,fill=mint)
            t.text((350,12),'13 x 13    /    seed 7    /    30 replay steps per second    /    timings from separate silent runs',font=small,fill=muted)
            t.text((1458,18),'LOAD' if i<0 else f'STEP    {i:03d}',font=heading,anchor='rm',fill=ink)
            shots=[frame(f,i+1) for f in fs]
            if key=='rgb':
                diff,pixels=highlight(*shots)
                shots.append(diff)
            for j,shot in enumerate(shots):
                x=8+j*488
                t.rectangle((x,39,x+479,410),fill='#142635')
                t.text((x+9,45),titles[j],font=heading,fill=ink)
                screen.paste(shot,(x,73))
                if i<0:continue
                r=timing[j][i]
                if key=='rgb' and j==2:
                    t.text((x+10,358),f'{pixels:,} changed pixels',font=heading,fill=amber if pixels else mint)
                    t.text((x+10,386),'480 x 272 RGB     /     alpha and padding excluded',font=small,fill=muted)
                    continue
                fps=r['frame']/1000
                t.text((x+9,353),f'{fps:7.3f} ms',font=small,fill=pink if fps>17 else mint)
                t.text((x+136,353),f"apply {r['apply']/1000:5.3f}    GE wait {r['ge_wait']/1000:6.3f} ms",font=small,fill=ink)
                elapsed=0
                for k,color in segments:
                    a=round(460*elapsed/34000)
                    elapsed+=r[k]
                    b=min(460,round(460*elapsed/34000))
                    if b>a:t.rectangle((x+10+a,380,x+9+b,396),fill=color)
                xx=x+10+round(460*16683/34000)
                t.line((xx,375,xx,401),fill='white',width=2)
                if i in (108,117,131):
                    t.text((x+466,388),'SAVE / LOAD',anchor='rm',font=label,fill=amber,stroke_width=2,stroke_fill='black')
            if i in (315,345,397):screen.save(str(dest)+f'-{i}.png')
            proc.stdin.write(screen.tobytes())
        proc.stdin.close()
        assert proc.wait()==0
    print(key,flush=True)
if __name__=='__main__':
    for key in sys.argv[1:] or ['timing','range','rgb','final']:
        render(key)
