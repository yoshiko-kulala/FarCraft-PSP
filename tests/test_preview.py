"""Build guards for the independent PPSSPP preview. No SDK required."""
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest


class PreviewBuild(unittest.TestCase):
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
                ("ppsspp", {"FC_RESTORE_TRIAL": "full"}), ("ppsspp", {"FC_POOL": "off"}),
            ):
                with self.subTest(target=target, override=override):
                    command = ["bash", scripts / "build.sh", "rust", target, "1"]
                    result = subprocess.run(command, env=env | override, capture_output=True)
                    self.assertEqual(result.returncode, 2, result.stderr)
                    self.assertFalse((root / "build").exists())
