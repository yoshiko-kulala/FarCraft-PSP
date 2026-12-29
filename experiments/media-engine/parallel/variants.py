"""PPSSPP ONLY. Keep optional quality/render variants separate from the four-way suite."""
from bench import run
for d in [512,1024,2048]:
    for flag in (0,4):
        run(f"lod-{d}-{flag}",d=d,kind=2,n=180,flags=flag)
for flag in (0,128):
    run(f"idle-{flag}",kind=5,n=60,d=2048,flags=flag)
for flag in (0,16,64,80,8,2):
    run(f"draw-{flag}",kind=2,n=120,flags=flag)
