"""PPSSPP ONLY. Exercise the interactive entry without FCPLAN or injected game state."""
from run import build, out
import os
import struct
import subprocess
from pathlib import Path
from tempfile import TemporaryDirectory
from PIL import Image, ImageChops
import zlib

def exercise(variant,flight_only=False):
    enabled=variant=="me"
    app=build/f"PPSSPP_ONLY-{variant}"/"EBOOT.PBP"
    with TemporaryDirectory(dir=build) as tmp:
        b=Path(tmp)
        for path in ("ms/PSP","nand","home","tmp"):
            (b/path).mkdir(parents=True)
        env=dict(os.environ,HOME=str(b/"home"),TMPDIR=str(b/"tmp"))
        for key in ("CONFIG","CACHE","DATA","STATE"):
            env[f"XDG_{key}_HOME"]=str(b/"home"/key)
        def play(name,keys,shots,end):
            label=f"PPSSPP_ONLY-{variant}-{name}"
            captures=",".join(f"{t}:{b}/{tag}.png" for t,tag in shots)
            cmd=[env["HEADLESS"],"--cpu=jit","--log","--loglevel=4","--graphics=software",
                 f"--memstick={b}/ms",f"--nand={b}/nand","--timeout-wall=180",
                 "--me-core" if enabled else "--me-core=false",f"--press={keys}",
                 f"--screenshot-at={captures}",f"--timeout-emulated={end}",str(app)]
            path=out/f"{label}.log"
            with path.open("wb") as log:
                r=subprocess.run(cmd,env=env,cwd=b,stdout=log,stderr=subprocess.STDOUT,timeout=190)
            for _,tag in shots:
                (b/f"{tag}.png").replace(out/f"PPSSPP_ONLY-{variant}-{tag}.png")
            text=path.read_text(errors="replace")
            assert not r.returncode and "FC EXIT" in text and "sceKernelExitGame" in text
            assert ("Media Engine created" in text)==enabled and "SIGSEGV" not in text
            if variant!="baseline":
                assert "stopped=1" in text and "errors=0" in text
                assert f"core={int(enabled)} mode=" in text
            print(label,"PASS",flush=True)
        if flight_only:
            play("free","3:1,3.3:16,3.5:512:2.1,5.9:8,6.2:16,6.5:16384",
                 [(3.8,"launch"),(5.5,"cruise")],8)
            return
        # Build mode, pitch down, place, pause, save, resume, quit.
        play("save","3:64,3.3:16384:0.33,3.8:512,4.3:8,4.6:64,4.9:64,5.2:64,5.5:16384,6:8,6.3:8,6.6:16,6.9:16384",
             [(1,"title"),(2.8,"explore"),(4.2,"built"),(5.9,"saved"),(6.8,"exit")],9)
        slot=b/"ms/PSP/FARCRAFT_DEV/A.FCS"
        data=slot.read_bytes()
        assert struct.unpack_from("<III",data,4)==(2,1,7)
        assert struct.unpack_from("<I",data,64)[0]==1
        assert zlib.crc32(data[:-4])==int.from_bytes(data[-4:],"little")
        # Confirm load, resume, leave build mode, toggle HUD and glide, quit.
        play("load","3:8,3.3:64,3.6:64,3.9:64,4.2:64,4.5:16384,4.8:16384,7.8:8,8.3:64,8.6:1,8.9:16,9.2:512:0.6,10.1:8,10.4:16,10.7:16384",
             [(4.7,"confirm"),(7.6,"loaded"),(8.1,"restored"),(9.9,"flight")],13)
        assert data==slot.read_bytes()
        a,b=[Image.open(out/f"PPSSPP_ONLY-{variant}-{tag}.png").convert("RGB")
             for tag in ("built","restored")]
        assert ImageChops.difference(a,b).getbbox() is None
        print(variant,"restore RGB PASS",flush=True)

if __name__=="__main__":
    import sys
    for variant in sys.argv[1:] or ("me","cpu","baseline"):
        exercise(variant)
        exercise(variant,True)
