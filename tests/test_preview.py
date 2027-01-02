"""Build guards for the independent PPSSPP preview. No SDK required."""
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest


sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools/automation"))
from check_adhoc import check_variant


class PreviewBuild(unittest.TestCase):
    def test_room_variants_use_separate_saves(self):
        trace = "FC PREVIEW QUADS\nFC EDIT AUTO\nFC EXIT\n"
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            check_variant("FC EXIT", root, False)
            check_variant(trace, root, True)
            for malformed in (trace + trace, "FC PREVIEW QUADS", trace + "FC INTERVALS stable 1 0"):
                with self.assertRaises(RuntimeError):
                    check_variant(malformed, root, True)
            with self.assertRaises(RuntimeError):
                check_variant(trace, root, False)
            (root / "FARCRAFT_DEV").mkdir()
            with self.assertRaises(RuntimeError):
                check_variant(trace, root, True)
            (root / "FARCRAFT_PREVIEW").mkdir()
            with self.assertRaises(RuntimeError):
                check_variant("FC EXIT", root, False)

    def test_rejects_unsupported_combinations_before_build(self):
        setup = Path(__file__).resolve().parents[1] / "tools/setup"
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            scripts = root / "tools/setup"
            scripts.mkdir(parents=True)
            for name in ("env.sh", "build.sh"):
                shutil.copy(setup / name, scripts / name)
            env = dict(PATH=os.environ["PATH"], FC_SCENE="play", FC_RENDER="splice-quads")
            for target, override in (
                ("psp", {}), ("ppsspp", {"FC_RENDER": "splice-xz"}),
                ("ppsspp", {"FC_VIEW": "sky"}), ("ppsspp", {"FC_RADIUS": "4"}),
                ("ppsspp", {"FC_FAR": "1024"}), ("ppsspp", {"FC_CLIP": "ge"}),
                ("ppsspp", {"FC_BUDGET": "4"}), ("ppsspp", {"FC_ROOM_TRACE": "1"}),
                ("psp", {"FC_EDIT_MS": "auto", "FC_LIGHTING": "deferred"}),
                ("ppsspp", {"FC_EDIT_MS": "auto"}),
                ("ppsspp", {"FC_EDIT_MS": "auto", "FC_LIGHTING": "deferred", "FC_RENDER": "stable"}),
                ("ppsspp", {"FC_EDIT_MS": "6", "FC_LIGHTING": "deferred"}),
                ("ppsspp", {"FC_EDIT_MS": "6", "FC_TIMELINE": "1"}),
                ("ppsspp", {"FC_EDIT_MS": "1", "FC_TIMELINE": "1", "FC_LIGHTING": "deferred"}),
                ("ppsspp", {"FC_RENDER": "stable", "FC_EDIT_MS": "4",
                            "FC_TIMELINE": "1", "FC_LIGHTING": "deferred"}),
                ("psp", {"FC_RENDER": "stable", "FC_TIMELINE": "1"}),
                ("ppsspp", {"FC_RENDER": "stable", "FC_TIMELINE": "1", "FC_ROOM_TRACE": "1"}),
                ("psp", {"FC_RENDER": "stable", "FC_MESH_ALLOC": "early-words"}),
                ("ppsspp", {"FC_RENDER": "stable", "FC_MESH_ALLOC": "early-words"}),
                ("ppsspp", {"FC_MESH_ALLOC": "early-words"}),
                ("ppsspp", {"FC_MESH_ALLOC": "early-words", "FC_EDIT_MS": "auto",
                            "FC_LIGHTING": "deferred", "FC_TIMELINE": "1"}),
                *(("psp", {"FC_RENDER": "stable", "FC_LIGHTING": mode})
                  for mode in ("cycle", "fair", "bank", "batch", "initial")),
                ("ppsspp", {"FC_LIGHTING": "bank"}),
                ("ppsspp", {"FC_RENDER": "stable", "FC_LIGHTING": "batch", "FC_ROOM_TRACE": "1"}),
                ("ppsspp", {"FC_RENDER": "stable", "FC_LIGHTING": "batch", "FC_RADIUS": "4"}),
                ("ppsspp", {"FC_RENDER": "stable", "FC_LIGHTING": "batch", "FC_FAR": "1024"}),
                ("ppsspp", {"FC_RENDER": "stable", "FC_LIGHTING": "batch", "FC_MESH_ALLOC": "grow"}),
                ("psp", {"FC_RENDER": "stable", "FC_RESTORE_TRIAL": "early"}),
                ("psp", {"FC_RENDER": "stable", "FC_RESTORE_TRIAL": "early-align"}),
                ("psp", {"FC_RENDER": "stable", "FC_RESTORE_TRIAL": "early-words"}),
                ("psp", {"FC_RENDER": "stable", "FC_RESTORE_TRIAL": "early-five"}),
                ("ppsspp", {"FC_RESTORE_TRIAL": "early"}),
                ("ppsspp", {"FC_RESTORE_TRIAL": "full"}), ("ppsspp", {"FC_POOL": "off"}),
                ("ppsspp", {"FC_POOL": "walls"}),
                *((target, {"FC_RENDER": "stable", "FC_LAVA_LIGHT": mode})
                  for target in ("psp", "ppsspp") for mode in ("spare", "bank", "batch", "rim", "tone", "hue", "current", "streams", "falls")),
                ("ppsspp", {"FC_RENDER": "stable", "FC_TIMELINE": "1",
                            "FC_EDIT_COPY": "sections", "FC_LAVA_LIGHT": "bank"}),
                ("psp", {"FC_RENDER": "stable", "FC_LAVA_LIGHT": "bounds"}),
                ("ppsspp", {"FC_RENDER": "stable", "FC_LAVA_LIGHT": "bounds"}),
                ("psp", {"FC_RENDER": "stable", "FC_LAVA_LIGHT": "1"}),
                ("ppsspp", {"FC_RENDER": "stable", "FC_LAVA_LIGHT": "1"}),
                ("ppsspp", {"FC_TIMELINE": "1", "FC_LAVA_LIGHT": "1"}),
                *(("ppsspp", {"FC_RENDER": "stable", "FC_TIMELINE": "1", "FC_LAVA_LIGHT": "1", key: value})
                  for key, value in (("FC_SHALLOWS", "4"), ("FC_WADE", "1"), ("FC_SHORE", "1"),
                                     ("FC_LIGHTING", "classic"), ("FC_LAVA_LIGHT", "2"))),
                ("psp", {"FC_RENDER": "stable", "FC_SHALLOWS": "4"}),
                ("ppsspp", {"FC_RENDER": "stable", "FC_SHALLOWS": "8"}),
                ("ppsspp", {"FC_RENDER": "stable", "FC_TIMELINE": "1", "FC_SHALLOWS": "9"}),
                ("ppsspp", {"FC_TIMELINE": "1", "FC_SHALLOWS": "4"}),
                ("psp", {"FC_RENDER": "stable", "FC_TIMELINE": "1", "FC_SHORE": "camp"}),
                ("ppsspp", {"FC_RENDER": "stable", "FC_SHORE": "camp"}),
                *(("ppsspp", {"FC_RENDER": "stable", "FC_TIMELINE": "1", "FC_SHORE": "camp", key: value})
                  for key, value in (("FC_WADE", "1"), ("FC_SHALLOWS", "4"), ("FC_SEA_REFILL", "1"))),
                ("psp", {"FC_RENDER": "stable", "FC_WADE": "1"}),
                ("ppsspp", {"FC_RENDER": "stable", "FC_WADE": "1"}),
                ("ppsspp", {"FC_TIMELINE": "1", "FC_WADE": "1"}),
            ):
                with self.subTest(target=target, override=override):
                    command = ["bash", scripts / "build.sh", "rust", target, "1"]
                    result = subprocess.run(command, env=env | override, capture_output=True)
                    self.assertEqual(result.returncode, 2, result.stderr)
                    self.assertFalse((root / "build").exists())
