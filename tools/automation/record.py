"""Encode original PSP frames from an isolated PPSSPP run. Requires optional FFmpeg."""
import argparse
import os
from pathlib import Path
import secrets
import shutil
import subprocess
from tempfile import TemporaryDirectory

from run_benchmark import FLIGHTS, LOCAL, ROOT, verify


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("route", choices=(*FLIGHTS, "walk", "build", "geology", "underground", "rail", "railstep"))
    parser.add_argument("--duration", type=int, choices=range(1, 16), default=6)
    parser.add_argument("--seed", type=int, default=7)
    parser.add_argument("--clip", choices=("standard", "ge", "overlap"), default="standard",
                        help="PPSSPP experiment for the near clipping correction")
    parser.add_argument("--renderer", choices=("stable", "paced", "staged", "ahead", "projected", "sphere", "lattice", "rim", "border", "guard", "water", "predict", "origin", "batch", "masks", "buried", "slices", "adaptive", "seams", "occlusion", "slabs", "sections", "balanced"), default="stable")
    parser.add_argument("--keep-source", action="store_true", help="retain uncompressed frames for comparison")
    args = parser.parse_args()
    if args.route not in FLIGHTS and args.renderer in ("paced", "staged", "ahead"):
        parser.error("streaming list recordings require a flight")
    movie = "glide.mp4" if args.route in FLIGHTS else f"{args.route}.mp4"
    ffmpeg = shutil.which("ffmpeg")
    if not ffmpeg:
        parser.error("add FFmpeg to PATH to record a video")
    os.umask(0o077)
    clip = "" if args.clip == "standard" else f"-{args.clip}"
    dest = ROOT / "results/videos" / f"{args.route}-{args.renderer}{clip}-{secrets.token_hex(4)}"
    dest.mkdir(parents=True)
    print(dest, flush=True)
    folder = ROOT / "build/movie"
    with (dest / "build.log").open("wb") as log:
        subprocess.run([ROOT / "tools/setup/build.sh", "rust", "ppsspp", str(args.duration)],
                       env=dict(os.environ, FC_MODE=args.route, FC_CLIP=args.clip, FC_RENDER=args.renderer, FC_SCENE="movie", FC_SEED=str(args.seed)),
                       stdout=log, stderr=subprocess.STDOUT, check=True)
    verify(folder, "farcraft-psp.prx")
    with TemporaryDirectory(dir=LOCAL) as tmp, (dest / "run.log").open("wb") as log:
        subprocess.run([LOCAL / "squashfs-root/bin/PPSSPPHeadless", "--graphics=software",
                        f"--memstick={tmp}", folder / "EBOOT.PBP"], env=dict(os.environ, HOME=tmp),
                       cwd=tmp, stdout=log, stderr=subprocess.STDOUT, timeout=60+30*args.duration, check=True)
        raw = Path(tmp) / "FCFRAMES.RAW"
        if raw.stat().st_size != 512*272*4*30*args.duration:
            raise ValueError("incomplete recording")
        if args.keep_source:
            shutil.copyfile(raw, dest / "frames.rgba")
        subprocess.run([ffmpeg, "-v", "error", "-n", "-f", "rawvideo", "-pixel_format", "rgba",
                        "-video_size", "512x272", "-framerate", "30", "-i", raw, "-vf", "crop=480:272:0:0",
                        "-an", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "16", "-movflags",
                        "+faststart", dest / movie], check=True)


if __name__ == "__main__":
    main()
