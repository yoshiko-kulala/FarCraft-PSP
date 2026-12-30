"""Host-side limits, ordering and privacy of terrain overrides."""
import json
from pathlib import Path
import shutil
import struct
import sys
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
import zlib

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools/automation"))
import terrain_tiles as tiles
from check_shallows import check_distant_water, trial_pack


class TerrainTileTests(unittest.TestCase):
    def setUp(self):
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.folder = Path(tmp.name)
        self.manifest = self.folder / "manifest.json"
        self.tile = {"band": "liquid", "file": "local.png", "creator": "test-only author",
                     "license": "local", "source": "synthetic test", "redistributable": False}
        (self.folder / "local.png").write_bytes(b"liquid")

    def compile(self, *entries):
        self.manifest.write_text(json.dumps({"version": 1, "tiles": entries}))
        return tiles.compile_pack(self.manifest)

    def test_distant_sea_is_distinct_from_the_bank(self):
        sea = bytes([58, 136, 173])*1200
        dim = bytes([43, 102, 130])*1200
        bank = bytes([90, 80, 80])*(62*480-1200)
        self.assertEqual(check_distant_water(sea+bank, dim+bank), 1200)
        for wrong in (sea+bank, dim+bytes(len(bank)), bytes(len(sea))+bank):
            with self.assertRaises(ValueError):
                check_distant_water(sea+bank, wrong)

    def test_mask_sorted_payload_and_private_metadata(self):
        (self.folder / "second.png").write_bytes(b"grass")
        with patch.object(tiles, "convert", side_effect=lambda x: x[:1]*128):
            pack = self.compile(self.tile, dict(self.tile, band="grass", file="second.png"))
        expected = b"FCAT\x01\x11\x00\x00" + b"g"*128 + b"l"*128
        self.assertEqual(pack, expected + struct.pack("<I", zlib.crc32(expected)))

    def test_reject_bad_sources_and_duplicate_keys_before_decoding(self):
        with patch.object(tiles, "convert") as decode:
            for change in ({"band": "unknown"}, {"file": "../local.png"}, {"creator": ""},
                           {"file": str(self.folder / "local.png")}, {"license": "  "},
                           {"redistributable": 1}, {"source": 7}):
                with self.assertRaises((ValueError, OSError)):
                    self.compile(dict(self.tile, **change))
            with self.assertRaises(ValueError):
                self.compile(self.tile, self.tile)
            with self.assertRaises(ValueError):
                self.compile()
            self.manifest.write_bytes(b'{"version":2,"version":1,"tiles":[]}')
            with self.assertRaisesRegex(ValueError, "duplicate manifest key"):
                tiles.compile_pack(self.manifest)
            decode.assert_not_called()

    def test_opaque_t4_low_nibble_first(self):
        row = b"".join(bytes([i*17]*3+[255]) for i in range(16))
        self.assertEqual(tiles.encode_indices(row*16), bytes.fromhex("1032547698badcfe")*16)
        for data in (row, row*16+b"0", row*15+row[:-1]+b"\xfe"):
            with self.assertRaises(ValueError):
                tiles.encode_indices(data)

    def test_bad_png_never_reaches_decoder(self):
        def chunk(data):
            return struct.pack(">I", len(data)-4) + data + struct.pack(">I", zlib.crc32(data))

        start = b"\x89PNG\r\n\x1a\n"
        header = chunk(b"IHDR" + struct.pack(">II5B", 16, 16, 8, 6, 0, 0, 0))
        others = chunk(b"acTL" + bytes(8))
        end = chunk(b"IEND")
        big = chunk(b"IHDR" + struct.pack(">II5B", 16, 256, 8, 6, 0, 0, 0))
        with patch.object(tiles.subprocess, "run") as decoder:
            for body in [b"", big+end, header, header+header+end, header+end+b"x", header+end+end,
                         header+others+end, header+end[:-1]+b"\x00"]:
                with self.assertRaises(ValueError):
                    tiles.convert(start+body)
            decoder.assert_not_called()

    @unittest.skipUnless(shutil.which("ffmpeg"), "optional FFmpeg unavailable")
    def test_png_to_fcat(self):
        pack = trial_pack(self.folder)
        self.assertEqual(len(pack), 140)
        self.assertEqual(pack[:8], b"FCAT\x01\x10\x00\x00")
        self.assertGreater(len(set(pack[8:-4])), 20)
        self.assertEqual(struct.unpack("<I", pack[-4:])[0], zlib.crc32(pack[:-4]))
