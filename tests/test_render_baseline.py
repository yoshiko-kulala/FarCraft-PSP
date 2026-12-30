"""Guards on the offline stable renderer summary."""
import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools/automation"))
from render_baseline import CASES, suite, trial


class RenderSuite(unittest.TestCase):
    def setUp(self):
        self.rows = [
            dict(scenario=s, mode=m, view=v, git="abc", dirty=False, target="ppsspp",
                 language="rust", seed=7, duration_s=2, capture=True, profile="release", rust_opt=None,
                 clip="standard", budget_ms=14, cpu_mhz=222, bus_mhz=111, sdk="test", emulator="test",
                 renderer="stable", terrain="balanced", detail_radius=6, far_m=512, radius=6, distance_m=512)
            for s, m, v in CASES.values()
        ]

    def test_only_complete_sets_with_consistent_conditions(self):
        self.assertEqual(len(suite(reversed(self.rows))), 11)
        for batch in (self.rows[:-1], self.rows + self.rows[:1]):
            with self.assertRaises(ValueError):
                suite(batch)
        for key, value in dict(git="other", dirty=True, seed=8, mode="high", renderer="splice", timeline=True,
                               cpu_mhz=333, bus_mhz=166, target="psp", emulator="new", duration_s=3,
                               far_m=1024, distance_m=1024, radius=8, terrain="quality", budget_ms=4).items():
            with self.subTest(field=key), self.assertRaises(ValueError):
                suite([self.rows[0] | {key: value}, *self.rows[1:]])

    def test_hardware_requires_one_memory_configuration(self):
        rows = [r | dict(target="psp", firmware="test", model_id=2, partition_bytes=32 << 20)
                for r in self.rows]
        self.assertEqual(len(suite(rows)), 11)
        rows[1]["partition_bytes"] = 55 << 20
        with self.assertRaises(ValueError):
            suite(rows)

    def test_summary_cannot_override_logged_timing(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp)
            info = self.rows[0] | dict(run_id="a", build_id="b", result="ok", phase="done", fps=60)
            (path / "result.json").write_text(json.dumps(info))
            (path / "stdout.log").write_text("test")
            with patch("render_baseline.parse", return_value={"fps": 30}):
                with self.assertRaisesRegex(ValueError, "fps differs"):
                    trial(path)
            with patch("render_baseline.parse", return_value={"fps": 60}):
                with self.assertRaisesRegex(ValueError, "missing raw counters"):
                    trial(path)
