import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools/device"))
import install_link


class InstallTest(unittest.TestCase):
    def test_new_directory_only(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            src = root / "EBOOT.PBP"
            src.write_bytes(b"sample")
            with patch("builtins.print"):
                install_link.copy_new(root, "FARCRAFT", [src])
            src.write_bytes(b"modified")
            with self.assertRaises(FileExistsError):
                install_link.copy_new(root, "FARCRAFT", [src])
            self.assertEqual((root / "FARCRAFT/EBOOT.PBP").read_bytes(), b"sample")

    def test_refuse_low_space(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(install_link.shutil, "disk_usage") as usage:
            root = Path(tmp)
            src = root / "EBOOT.PBP"
            src.write_bytes(b"test")
            usage.return_value.free = 10
            with self.assertRaises(SystemExit):
                install_link.copy_new(root, "FARCRAFT", [src])
            self.assertFalse((root / "FARCRAFT").exists())
