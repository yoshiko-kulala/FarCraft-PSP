"""Compile local 16x16 opaque PNGs to a PPSSPP terrain override, without embedding them."""
import argparse
import json
import os
from pathlib import Path
import secrets
import struct
import subprocess
import zlib

ROOT = Path(__file__).resolve().parents[2]
BANDS = ("grass", "soil", "rock", "sand", "liquid", "wood", "leaves", "other")
LIMIT = 65536


def bounded(path):
    with path.open("rb") as src:
        data = src.read(LIMIT + 1)
    if not data or len(data) > LIMIT:
        raise ValueError("expected 1..65536 bytes")
    return data


def unique(pairs):
    out = {}
    for key, value in pairs:
        if key in out:
            raise ValueError("duplicate manifest key")
        out[key] = value
    return out


def validate_png(data):
    if not data.startswith(b"\x89PNG\r\n\x1a\n"):
        raise ValueError("expected PNG")
    offset = 8
    while offset + 12 <= len(data):
        length, tag = struct.unpack_from(">I4s", data, offset)
        end = offset + 8 + length
        if end + 4 > len(data) or zlib.crc32(data[offset+4:end]) != int.from_bytes(data[end:end+4], "big"):
            raise ValueError("damaged PNG")
        if offset == 8:
            if (tag != b"IHDR" or length != 13 or
                    struct.unpack_from(">IIB", data, offset+8) != (16, 16, 8)):
                raise ValueError("expected 16x16, 8-bit samples")
        elif tag in (b"IHDR", b"acTL", b"fcTL", b"fdAT"):
            raise ValueError("expected a single still PNG")
        if tag == b"IEND":
            if length or end + 4 != len(data):
                raise ValueError("invalid PNG end marker or trailing bytes")
            return
        offset = end + 4
    raise ValueError("incomplete PNG or trailing bytes")


def convert(data):
    validate_png(data)
    rgba = subprocess.run([
        "ffmpeg", "-v", "error", "-xerror", "-f", "image2pipe", "-c:v", "png", "-i", "pipe:0",
        "-frames:v", "1", "-pix_fmt", "rgba", "-f", "rawvideo", "pipe:1",
    ], input=data, stdout=subprocess.PIPE, timeout=10, check=True).stdout
    return encode_indices(rgba)


def encode_indices(rgba):
    if len(rgba) != 1024 or any(alpha != 255 for alpha in rgba[3::4]):
        raise ValueError("expected an opaque tile")
    pixels = bytearray(128)
    for i, (r, g, b, _) in enumerate(struct.iter_unpack("4B", rgba)):
        luma = (77*r + 150*g + 29*b + 128) >> 8
        pixels[i//2] |= ((luma+8)//17) << (4*(i % 2))
    return bytes(pixels)


def compile_pack(manifest):
    config = json.loads(bounded(manifest), object_pairs_hook=unique)
    if (type(config) is not dict or set(config) != {"version", "tiles"}
            or type(config["version"]) is not int or config["version"] != 1
            or not isinstance(config["tiles"], list) or not 1 <= len(config["tiles"]) <= 8):
        raise ValueError("expected version 1 and 1..8 tiles")
    root = manifest.resolve().parent
    inputs = {}
    for entry in config["tiles"]:
        fields = {"band", "file", "creator", "source", "license"}
        if (type(entry) is not dict or set(entry) != fields | {"redistributable"}
                or type(entry["redistributable"]) is not bool
                or any(type(entry[k]) is not str or not entry[k].strip() for k in fields)):
            raise ValueError("each tile needs a band, file, creator, source, license and redistribution flag")
        key = entry["band"]
        if key not in BANDS or key in inputs:
            raise ValueError("duplicate or unknown terrain band")
        name = Path(entry["file"])
        path = (root / name).resolve(strict=True)
        if (name.is_absolute() or ".." in name.parts or path.parent != root
                or path.suffix.lower() != ".png" or not path.is_file()):
            raise ValueError("PNG must be in the manifest directory")
        inputs[key] = path
    mask = sum(1 << BANDS.index(key) for key in inputs)
    payload = b"FCAT\x01" + bytes([mask, 0, 0])
    for key in BANDS:
        if key in inputs:
            payload += convert(bounded(inputs[key]))
    return payload + struct.pack("<I", zlib.crc32(payload))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("manifest", type=Path)
    args = parser.parse_args()
    os.umask(0o077)
    try:
        pack = compile_pack(args.manifest)
    except (OSError, ValueError, subprocess.SubprocessError) as exc:
        parser.error(str(exc))
    folder = ROOT / "build" / f"local-tiles-{secrets.token_hex(4)}"
    folder.mkdir(parents=True)
    path = folder / "TERRAIN.FCT"
    with path.open("xb") as dest:
        dest.write(pack)
    print(f"{path.relative_to(ROOT)} ({len(pack)} bytes, local use only)")


if __name__ == "__main__":
    main()
