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

    def test_emulator_collection_has_only_the_eleven_fixed_routes(self):
        import ppsspp_baseline as runner
        for route in CASES.values():
            args = runner.command(route, 2)
            fields = dict(zip(args[2:-1:2], args[3:-1:2]))
            self.assertEqual(fields["--target"], "ppsspp")
            self.assertEqual(fields["--renderer"], "stable")
            self.assertEqual(fields["--terrain"], "balanced")
            self.assertEqual(args[-1], "--capture")
            self.assertEqual(tuple(fields[key] for key in ("--scenario", "--mode", "--view")), route)

    def test_collection_stops_if_a_trial_fails_or_the_revision_changes(self):
        import ppsspp_baseline as runner
        from contextlib import redirect_stdout
        from io import StringIO
        from subprocess import CalledProcessError, CompletedProcess
        with redirect_stdout(StringIO()), patch.object(runner.subprocess, "run") as execute:
            with patch.object(runner, "revision", return_value="abc"):
                execute.return_value = CompletedProcess([], 1, stdout="failed")
                with self.assertRaises(CalledProcessError):
                    runner.collect(2)
                execute.assert_called_once()
            execute.reset_mock()
            with patch.object(runner, "revision", side_effect=["abc", "def"]):
                execute.return_value = CompletedProcess([], 0, stdout="done")
                with self.assertRaisesRegex(RuntimeError, "HEAD changed"):
                    runner.collect(2)
                execute.assert_called_once()

    def test_collection_binds_raw_logs_to_cases_and_screens(self):
        import ppsspp_baseline as runner
        with tempfile.TemporaryDirectory() as tmp, patch.object(runner, "ROOT", Path(tmp)):
            folders = {key: Path(tmp) / "results" / "batch" / key for key in CASES}
            rows = {key: row | dict(run_id=key) for key, row in zip(CASES, self.rows)}
            for path in folders.values():
                path.mkdir(parents=True)
                (path / "screen.png").touch()
            with patch.object(runner, "trial", side_effect=lambda f: rows[f.name]), \
                    patch.object(runner, "markdown", return_value="tables"):
                output = runner.summarize("abc", folders, 2)
                self.assertEqual(output.count("/screen.png"), 11)
                self.assertNotIn(tmp, output)
                for key, value in (("target", "psp"), ("run_id", "another"), ("git", "wrong"),
                                   ("duration_s", 1), ("capture", False), ("view", "spin")):
                    with patch.dict(rows["still"], {key: value}), self.assertRaises(ValueError):
                        runner.summarize("abc", folders, 2)
                (folders["still"] / "screen.png").unlink()
                with self.assertRaisesRegex(ValueError, "missing final screenshot"):
                    runner.summarize("abc", folders, 2)
