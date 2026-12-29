import struct
import sys
import tempfile
from pathlib import Path
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools/automation"))
import run_benchmark as runner
from metrics import parse, check_power

LOG = ("PV old END 0\nPV abc START build head\nPV abc US 100000 200000 300000 400000\n"
       "PV abc END 4 1000000 2000 1500 222 111 55 1 0 -1\n")


class AutomationTest(unittest.TestCase):
    def test_statistics(self):
        row = parse(LOG, "abc", "build", "head", 1)
        self.assertEqual(row["fps"], 4)
        self.assertEqual(row["low_1pct_fps"], 2.5)
        self.assertEqual(row["median_ms"], 250)
        self.assertEqual(row["p95_ms"], 400)
        self.assertIsNone(row["temperature_c"])

    def test_reject_stale_truncated_or_inconsistent_logs(self):
        for log in (LOG.replace("abc", "previous"), LOG.replace("build", "stale"),
                    LOG.replace("head", "other"), LOG.replace("200000 ", ""),
                    LOG.replace("1000000", "1000001"), LOG[:-6], LOG + LOG):
            with self.subTest(log=log), self.assertRaises(ValueError):
                parse(log, "abc", "build", "head", 1)

    def test_power_interlocks(self):
        power = dict(externalPower=True, batteryPercent=40, batteryCelsius=None)
        check_power(power, [])
        for change in ({"externalPower": False}, {"batteryPercent": 9}, {"batteryCelsius": 46}):
            with self.assertRaises(RuntimeError):
                check_power(power | change, [])
        with self.assertRaises(RuntimeError):
            check_power(power, [42, 41])

    def test_reject_mismatched_pbp(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            prx = b"\x7fELF\x01\x01" + bytes(10) + b"\xa0\xff\x08\0" + bytes(64)
            pbp = b"\0PBP" + bytes(4) + struct.pack("<8I", *([40]*7), 40 + len(prx)) + prx
            (folder / "pvhello.prx").write_bytes(prx)
            (folder / "EBOOT.PBP").write_bytes(pbp)
            self.assertEqual(runner.verify(folder), prx)
            (folder / "EBOOT.PBP").write_bytes(pbp[:-1] + b"x")
            with self.assertRaises(ValueError):
                runner.verify(folder)

    def test_launch_timeout_is_never_retried(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(runner, "LOCAL", Path(tmp)), \
                patch.object(runner, "mode", return_value=["psplink"]), \
                patch.object(runner, "Link") as client:
            calls = []

            def call(name, **kwargs):
                calls.append(name)
                if name == "psp_launch":
                    raise TimeoutError
                return dict(version="v4.0.1", firmware="6.6.1", modelId=4, batteryPercent=50,
                            batteryMillivolts=3800, externalPower=True, modules=[], partial=False,
                            exceptions=[], sizeBytes=3, totalFreeBytes=2, maxFreeBlockBytes=1,
                            nextCursor="old")

            client.return_value.__enter__.return_value.call.side_effect = call
            with self.assertRaises(TimeoutError):
                runner.device({"run_id": "abc"}, Path(tmp), b"test", [])
            self.assertEqual(calls.count("psp_launch"), 1)
            self.assertNotIn("psp_reset", calls)
