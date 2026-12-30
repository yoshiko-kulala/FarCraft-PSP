"""Coverage diagnostics on a moving 3 by 3 grid with negative coordinates."""
import json
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools/automation"))
import record


class CoverageTest(unittest.TestCase):
    terrain = dict(frames=4, capture_hz=30, detail_radius=1, peak_fallback=2, final_fallback=1)
    log = ("FC COVER 0 2 -2 -1 2 2 14 5 0 0\n"
           "FC COVER 1 4 -1 -1 1 1 14 2 0 0\n"
           "FC COVER 2 6 -1 -1 0 0 14 0 0 0\n"
           "FC COVER 3 8 -1 -1 1 1 14 0 2 0\n")

    def test_world_coordinate_survives_shift_and_end_does_not_imply_resolution(self):
        result = record.coverage_metrics(self.log, self.terrain, 14)
        self.assertEqual(result["intervals"], [
            dict(chunk=[-3, -2], start=0, end=1, frames=1, reason="evicted"),
            dict(chunk=[-1, -2], start=0, end=2, frames=2, reason="resident"),
            dict(chunk=[-1, -1], start=3, end=4, frames=1, reason="end")])
        self.assertEqual((result["longest_run"], result["longest_chunk_run"], result["peak_pending"]), (2, 2, 2))
        self.assertEqual((result["chunk_frames"], result["frames_with_fallback"], result["center_missing"]), (4, 3, 1))
        self.assertEqual(json.loads(json.dumps(result)), result)

    def test_different_missing_chunks_do_not_form_one_long_wait(self):
        log = "".join(f"FC COVER {i} {2*(i+1)} 0 0 1 1 14 {1 << (i%2)} 0 0\n" for i in range(4))
        result = record.coverage_metrics(log, self.terrain | dict(peak_fallback=1), 14)
        self.assertEqual((result["longest_run"], result["longest_chunk_run"]), (4, 1))
        self.assertEqual(len(result["intervals"]), 4)

    def test_wait_percentiles_exclude_evictions_and_unfinished_requests(self):
        from frame_diff import wait_summary
        stats = wait_summary(record.coverage_metrics(self.log, self.terrain, 14))
        self.assertEqual(stats, dict(resolved=1, p50=2, p95=2, evicted=1, unfinished=1,
                                     longest_observed=2, nearest_ring=0, central_5x5_chunk_frames=4))

    def test_a_missing_edge_moves_into_the_central_square(self):
        from frame_diff import wait_summary
        # Same world key (3,0), now two cells away, never resolved.
        log = ("FC COVER 0 2 0 0 1 1 6 0 0 0 40 0 0 0\n"
               "FC COVER 1 4 1 0 1 1 6 0 0 0 20 0 0 0\n")
        info = self.terrain | dict(frames=2, detail_radius=3, peak_fallback=1)
        stats = wait_summary(record.coverage_metrics(log, info, 6))
        self.assertEqual(stats, dict(resolved=0, p50=None, p95=None, evicted=0, unfinished=1,
                                     longest_observed=2, nearest_ring=2, central_5x5_chunk_frames=1))

    def test_no_missing_detail(self):
        row = "FC COVER 0 2 1 3 0 0 8 0 0 0"
        metrics = record.coverage_metrics(row, self.terrain | dict(frames=1, peak_fallback=0, final_fallback=0), 8)
        self.assertEqual(metrics["intervals"], [])
        self.assertEqual(metrics["longest_chunk_run"], 0)

    def test_partial_inconsistent_or_out_of_range_trace(self):
        for bad in [self.log.split("\n", 1)[1], self.log * 2,
                    *(self.log.replace(old, new, 1) for old, new in [
                        ("0 2 -2", "0 4 -2"), ("0 2 -2", "1 2 -2"), ("14 5 0", "14 9 0"),
                        ("14 5 0", "14 -1 0"), ("14 5 0", "14 1 0"), ("14 5 0", "14 5"),
                        ("2 2 14", "10 2 14"), ("14 5", "2 5")])]:
            with self.subTest(log=bad), self.assertRaises(ValueError):
                record.coverage_metrics(bad, self.terrain, 14)
        with self.assertRaises(ValueError):
            record.coverage_metrics(self.log.replace(" 14 ", " 0 "), self.terrain, 0)
        for bad in [dict(peak_fallback=1), dict(final_fallback=2), dict(capture_hz=60)]:
            with self.assertRaises(ValueError):
                record.coverage_metrics(self.log, self.terrain | bad, 14)

    def test_comparison_checks_source_intervals_and_camera_grid(self):
        from tempfile import TemporaryDirectory
        from frame_diff import check_coverage, SIZE

        def recording(folder, budget, x=-6, mask="1000"):
            info = dict(terrain="balanced", detail_radius=6, slots=169, far_m=512, patches=361,
                        peak_fallback=1, final_fallback=1, frames=1, route="high", seed=7,
                        clip="standard", capture_hz=30, budget_ms=budget)
            log = (f"FC COVER 0 2 {x} -4 1 1 {budget} {mask}" + " 0"*12 + "\n"
                   "FC MOVIE 6 169 512 361 1 1\n")
            (folder / "terrain.json").write_text(json.dumps(info))
            (folder / "frames.rgba").write_bytes(bytes(SIZE))
            (folder / "run.log").write_text(log)
            (folder / "coverage.json").write_text(json.dumps(record.coverage_metrics(log, info, budget)))

        with TemporaryDirectory() as left, TemporaryDirectory() as right:
            a, b = Path(left), Path(right)
            recording(a, 14)
            recording(b, 4)
            self.assertEqual(check_coverage(a, b), [True])
            recording(b, 4, mask="800")
            self.assertEqual(check_coverage(a, b), [False])
            (b / "coverage.json").write_text("{}")
            with self.assertRaisesRegex(ValueError, "coverage summary"):
                check_coverage(a, b)
            recording(b, 4, x=-5)
            with self.assertRaisesRegex(ValueError, "trajectory"):
                check_coverage(a, b)

    def test_postwait_counters(self):
        from metrics import postwait_metrics
        self.assertEqual(postwait_metrics("FC POSTWAIT 0 0 0 0", 4)["postwait_us"], 0)
        self.assertEqual(postwait_metrics("FC POSTWAIT 3 14 2 18001", 4)["postwait_completed"], 2)
        for bad in ["", "0 0 0 1", "5 5 0 10", "1 8 1 10", "2 1 2 10", "2 5 3 10",
                    "1 1 0 -1", "1 1 0 0", "1 1 0 1\nFC POSTWAIT 1 1 0 1"]:
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                postwait_metrics("FC POSTWAIT " + bad, 4)

    def test_no_trace_for_prepared_lists_or_non_flight(self):
        from contextlib import redirect_stderr
        from io import StringIO
        for args in [["walk", "--coverage"], ["high", "--renderer", "ahead", "--coverage"],
                     ["walk", "--renderer", "aged"], ["build", "--renderer", "aged-ring"],
                     ["walk", "--renderer", "postwait"], ["high", "--renderer", "postwait30"],
                      ["high", "--renderer", "postwait", "--budget-ms", "6"],
                     ["turn", "--renderer", "staged", "--budget-ms", "4"]]:
            with patch.object(sys, "argv", ["record.py", *args]), redirect_stderr(StringIO()), \
                    patch.object(record.subprocess, "run") as run:
                with self.assertRaises(SystemExit):
                    record.main()
                run.assert_not_called()
